"""Build the self-contained Python runtime of Ailsa-Desk for one platform.

    uv run --project python --group build python tools/python-runtime/build.py --output dist

The result is a directory (and a .tar.gz of it) with a relocatable CPython, the packages pinned in
python/uv.lock and the service ailsa_desk_chem, reduced to what the service needs. runtime.toml lists
what stays, what goes and which licences are allowed; an unknown licence or library stops the build.
``runtime.json`` in the result tells the application how to start the service.
"""

from __future__ import annotations

import argparse
import compileall
import fnmatch
import gzip
import hashlib
import json
import os
import platform
import py_compile
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1] / "python"
CONFIG = tomllib.loads((HERE / "runtime.toml").read_text(encoding="utf-8"))

# target triple -> (platform name for uv, path of the interpreter, site-packages, compiled module suffix)
TARGETS = {
    "aarch64-apple-darwin": ("aarch64-apple-darwin", "bin/python3.14", "lib/python3.14", ".so"),
    "x86_64-unknown-linux-gnu": ("x86_64-manylinux_2_28", "bin/python3.14", "lib/python3.14", ".so"),
    "x86_64-pc-windows-msvc": ("x86_64-pc-windows-msvc", "python.exe", "Lib", ".pyd"),
}
# Oldest supported macOS; from version 14 on NumPy uses Apple's Accelerate instead of a bundled OpenBLAS.
MACOS_VERSION = "14.0"
# Isolated from the user's Python settings, no writing into the installed application, UTF-8 everywhere.
ARGUMENTS = ["-I", "-B", "-X", "utf8", "-m", "ailsa_desk_chem"]
NATIVE = re.compile(r"\.(so|dylib|pyd|dll|exe)$|\.so\.[\d.]+$")
# Libraries that every supported system provides.
SYSTEM_LIBRARIES = {
    "aarch64-apple-darwin": r"/usr/lib/.*|/System/Library/.*",
    "x86_64-unknown-linux-gnu": (
        r"ld-linux-x86-64\.so\.2|lib(c|dl|m|pthread|rt|util|gcc_s)\.so\.\d+|libstdc\+\+\.so\.6"
    ),
    "x86_64-pc-windows-msvc": (
        r"(?i)api-ms-win-.*|(kernel32|user32|advapi32|bcrypt|ole32|oleaut32|rpcrt4|shell32|shlwapi|version"
        r"|ws2_32|pathcch|ntdll|ucrtbase|bcryptprimitives|dbghelp)\.dll"
    ),
}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target", choices=TARGETS, default=host_target())
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cache", type=Path, help="directory for the downloaded interpreter")
    args = parser.parse_args()
    if sys.version_info[:2] != (3, 14):
        sys.exit("build.py needs Python 3.14, because it compiles the modules of the runtime")

    name = f"ailsa-desk-chem-{args.target}"
    root = args.output.resolve() / name
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)
    python = root / "python"
    with tempfile.TemporaryDirectory() as scratch:
        archive = download_interpreter(args.target, args.cache or Path(scratch))
        with tarfile.open(archive) as tar:
            tar.extractall(root, filter="tar")
    unpacked = size(python)

    library = python / TARGETS[args.target][2]
    site = library / "site-packages"
    prune_interpreter(python, library, args.target)
    install_packages(site, args.target)
    unpacked += size(site)
    prune_packages(site, args.target)
    shutil.copytree(
        PROJECT / "ailsa_desk_chem", site / "ailsa_desk_chem", ignore=shutil.ignore_patterns("__pycache__")
    )

    check_libraries(python, args.target)
    versions = distributions(site)
    licences = collect_licences(python, site, versions)
    remove_metadata(site)
    compile_modules(root)
    remove_empty_directories(root)
    write_manifest(root, args.target, versions, licences)
    if links := [p for p in root.rglob("*") if p.is_symlink()]:
        sys.exit(f"the runtime must not contain links: {links}")

    packed = pack(root, args.output.resolve() / f"{name}.tar.gz")
    report(args.target, versions, unpacked, root, packed)


def host_target() -> str | None:
    hosts = {
        ("Darwin", "arm64"): "aarch64-apple-darwin",
        ("Linux", "x86_64"): "x86_64-unknown-linux-gnu",
        ("Windows", "AMD64"): "x86_64-pc-windows-msvc",
    }
    return hosts.get((platform.system(), platform.machine()))


# ------------------------------------------------------------------------------------- interpreter


def download_interpreter(target: str, directory: Path) -> Path:
    pin = CONFIG["interpreter"]
    name = f"cpython-{pin['version']}+{pin['release']}-{target}-install_only_stripped.tar.gz"
    base = "https://github.com/astral-sh/python-build-standalone/releases/download"
    path = directory / name
    if not path.exists():
        directory.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(".part")
        with (
            urllib.request.urlopen(f"{base}/{pin['release']}/{name}", timeout=120) as source,
            part.open("wb") as sink,
        ):
            shutil.copyfileobj(source, sink)
        part.replace(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != pin["sha256"][target]:
        path.unlink()
        sys.exit(f"{name} does not have the pinned checksum")
    return path


def prune_interpreter(python: Path, library: Path, target: str) -> None:
    keep = CONFIG["keep"]["interpreter"]
    for path in sorted(python.rglob("*"), reverse=True):
        relative = path.relative_to(python).as_posix()
        inside = any(relative == k or relative.startswith(k + "/") for k in keep)
        if not inside and not any(k.startswith(relative + "/") for k in keep):
            remove(path)
    for pattern in CONFIG["drop"]["standard_library"]:
        for path in library.glob(pattern):
            remove(path)
    modules = python / "DLLs" if target.endswith("msvc") else library / "lib-dynload"
    for path in list(modules.iterdir()):
        if path.name.split(".")[0] not in CONFIG["keep"]["extension_modules"] and path.name != "libffi-8.dll":
            remove(path)
    for path in list(python.rglob("__pycache__")):
        remove(path)


# ---------------------------------------------------------------------------------------- packages


def install_packages(site: Path, target: str) -> None:
    """Install the locked packages; only wheels, only with the hashes from uv.lock."""
    uv = os.environ.get("UV", "uv")
    with tempfile.TemporaryDirectory() as scratch:
        requirements = Path(scratch) / "requirements.txt"
        export = ["export", "--project", PROJECT, "--frozen", "--no-default-groups", "--no-emit-project"]
        subprocess.run([uv, *export, "--quiet", "--output-file", requirements], check=True)
        install = ["pip", "install", "--target", site, "--python-platform", TARGETS[target][0]]
        install += ["--python-version", "3.14", "--only-binary", ":all:", "--no-deps", "--require-hashes"]
        environment = {**os.environ, "MACOSX_DEPLOYMENT_TARGET": MACOS_VERSION}
        subprocess.run([uv, *install, "--requirements", requirements], check=True, env=environment)


def prune_packages(site: Path, target: str) -> None:
    expected = {"numpy", "rdkit", "shiftpred", "numpy.libs", "rdkit.libs"}
    for path in list(site.iterdir()):
        if path.name not in expected and not path.name.endswith(".dist-info"):
            remove(path)
    for pattern in CONFIG["drop"]["numpy"]:
        for path in list((site / "numpy").glob(pattern)):
            remove(path)
    suffix = TARGETS[target][3]
    keep_only(site / "shiftpred", {site / "shiftpred" / k for k in CONFIG["keep"]["shiftpred"]})
    rdkit = site / "rdkit"
    kept = {rdkit / (k if k.endswith(".py") else k + suffix) for k in CONFIG["keep"]["rdkit"]}
    needed = set(kept)
    bundled = libraries_by_name(site)
    queue = [p for p in kept if p.suffix == suffix]
    while queue:
        for name in imports(queue.pop()):
            library = bundled.get(Path(name).name.lower())
            if library and library not in needed:
                needed.add(library)
                queue.append(library)
    keep_only(rdkit, needed)
    keep_only(site / "rdkit.libs", needed)


def keep_only(directory: Path, files: set[Path]) -> None:
    if not directory.exists():
        return
    if missing := [p for p in files if p.is_relative_to(directory) and not p.exists()]:
        sys.exit(f"runtime.toml keeps files that do not exist: {missing}")
    for path in list(directory.rglob("*")):
        if path.is_file() and path not in files:
            path.unlink()


# --------------------------------------------------------------------------------- shared libraries


def native_files(directory: Path) -> list[Path]:
    """Every file that contains compiled code, including programs without an extension."""
    magic = (b"\x7fELF", b"\xcf\xfa\xed\xfe", b"MZ")
    found = []
    for path in sorted(p for p in directory.rglob("*") if p.is_file()):
        with path.open("rb") as fh:
            if NATIVE.search(path.name) or fh.read(4).startswith(magic):
                found.append(path)
    return found


def libraries_by_name(directory: Path) -> dict[str, Path]:
    return {p.name.lower(): p for p in native_files(directory)}


def imports(path: Path) -> list[str]:
    import lief

    binary = lief.parse(path)
    if isinstance(binary, lief.PE.Binary):
        return [entry.name for entry in (*binary.imports, *binary.delay_imports)]
    if isinstance(binary, lief.MachO.Binary):
        return [library.name for library in binary.libraries]
    return list(binary.libraries)


def check_libraries(python: Path, target: str) -> None:
    """Every library must be in the runtime or part of the operating system."""
    bundled = libraries_by_name(python)
    system = re.compile(SYSTEM_LIBRARIES[target])
    missing = {
        f"{path.relative_to(python)} needs {name}"
        for path in native_files(python)
        for name in imports(path)
        if Path(name).name.lower() not in bundled and not system.fullmatch(name)
    }
    if missing:
        sys.exit("libraries are missing:\n  " + "\n  ".join(sorted(missing)))


# ---------------------------------------------------------------------------------------- licences


def distributions(site: Path) -> dict[str, str]:
    """Name and version of every installed distribution; its declared licence must be the expected one."""
    expected = CONFIG["licences"]["distributions"]
    versions = {}
    for path in sorted(site.glob("*.dist-info")):
        header = (path / "METADATA").read_text(encoding="utf-8").split("\n\n")[0]
        field = dict(line.split(": ", 1) for line in header.splitlines() if re.match(r"[A-Z][\w-]*: ", line))
        name, declared = field["Name"], field.get("License-Expression") or field.get("License")
        if expected.get(name) != declared:
            sys.exit(f"{name} declares the licence {declared!r}, runtime.toml expects {expected.get(name)!r}")
        versions[name] = field["Version"]
    if versions.keys() != expected.keys():
        sys.exit(f"installed {sorted(versions)}, runtime.toml expects {sorted(expected)}")
    return versions


def collect_licences(python: Path, site: Path, versions: dict[str, str]) -> list[dict]:
    natives = {p.relative_to(python).as_posix(): False for p in native_files(python)}
    everything = [p.relative_to(python).as_posix() for p in python.rglob("*") if p.is_file()]
    entries = []
    for component in CONFIG["component"]:
        files = [
            f for f in everything if any(fnmatch.fnmatchcase(f, pattern) for pattern in component["files"])
        ]
        if not files:
            continue
        check_licence(component)
        natives.update({f: True for f in files if f in natives})
        text = HERE / "licenses" / component["text"]
        if not text.exists():
            text = next(site.glob(component["text"]), None)
        if text is None:
            sys.exit(f"no licence text for {component['name']}")
        entry = {"name": component["name"], "licence": component["licence"]}
        if version := versions.get(component["name"].lower()):
            entry["version"] = version
        if component["name"] == "CPython":
            entry["version"] = CONFIG["interpreter"]["version"]
        if exception := CONFIG["licences"]["exceptions"].get(component["licence"]):
            entry["note"] = exception["reason"]
        entries.append({**entry, "text": text.read_text(encoding="utf-8")})
    if unknown := [f for f, known in natives.items() if not known]:
        sys.exit("no component in runtime.toml covers:\n  " + "\n  ".join(unknown))
    return entries


def check_licence(component: dict) -> None:
    licence = component["licence"]
    exception = CONFIG["licences"]["exceptions"].get(licence)
    if exception and exception["component"] == component["name"]:
        return
    if refused := [x for x in licence.split(" AND ") if x not in CONFIG["licences"]["allowed"]]:
        sys.exit(f"{component['name']}: the licence {' and '.join(refused)} is not allowed")


# --------------------------------------------------------------------------------------- finishing


def remove_metadata(site: Path) -> None:
    """Keep the empty dist-info directories' names (ping reports them) and drop their contents."""
    for path in site.glob("*.dist-info"):
        for item in list(path.iterdir()):
            if item.name != "METADATA":
                remove(item)


def compile_modules(root: Path) -> None:
    # Unchecked: Python trusts the compiled file even when unpacking has changed the time of the source,
    # and never tries to write into the installed application.
    done = compileall.compile_dir(
        root,
        quiet=1,
        stripdir=str(root),
        prependdir="",
        workers=0,
        invalidation_mode=py_compile.PycInvalidationMode.UNCHECKED_HASH,
    )
    if not done:
        sys.exit("a module does not compile")


def write_manifest(root: Path, target: str, versions: dict[str, str], licences: list[dict]) -> None:
    source = (PROJECT / "ailsa_desk_chem" / "__init__.py").read_text(encoding="utf-8")
    manifest = {
        "service": "ailsa-desk-chem",
        "version": re.search(r'__version__ = "(.+)"', source)[1],
        "target": target,
        "executable": f"python/{TARGETS[target][1]}",
        "arguments": ARGUMENTS,
        "python": CONFIG["interpreter"]["version"],
        "libraries": versions,
        "components": [{k: v for k, v in x.items() if k != "text"} for x in licences],
    }
    write_text(root / "runtime.json", json.dumps(manifest, indent=2) + "\n")
    rule = "=" * 100
    parts = ["Third-party software in the Python runtime of Ailsa-Desk\n"]
    for x in licences:
        title = f"{x['name']} {x.get('version', '')}".strip()
        note = f"\n{x['note']}" if "note" in x else ""
        parts.append(f"{rule}\n{title}\nLicence: {x['licence']}{note}\n{rule}\n\n{x['text'].strip()}\n")
    write_text(root / "THIRD-PARTY-LICENSES.txt", "\n".join(parts))


def write_text(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8", newline="\n")


def pack(root: Path, path: Path) -> Path:
    """Archive with fixed order, times and owners, so that equal contents give equal archives."""

    def normalise(info: tarfile.TarInfo) -> tarfile.TarInfo:
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        info.mtime = 1_577_836_800  # 2020-01-01
        executable = info.isdir() or info.mode & 0o100
        info.mode = 0o755 if executable else 0o644
        return info

    with path.open("wb") as raw, gzip.GzipFile("", "wb", 9, raw, mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w", format=tarfile.PAX_FORMAT) as tar:
            tar.add(root, root.name, recursive=False, filter=normalise)
            for item in sorted(root.rglob("*")):
                tar.add(
                    item,
                    f"{root.name}/{item.relative_to(root).as_posix()}",
                    recursive=False,
                    filter=normalise,
                )
    return path


def report(target: str, versions: dict[str, str], unpacked: int, root: Path, packed: Path) -> None:
    digest = hashlib.sha256(packed.read_bytes()).hexdigest()
    lines = [
        f"### Python runtime for {target}",
        "",
        "| | |",
        "|---|---|",
        f"| CPython | {CONFIG['interpreter']['version']} |",
        *(f"| {name} | {version} |" for name, version in versions.items()),
        f"| before pruning | {unpacked / 1e6:.1f} MB |",
        f"| unpacked | {size(root) / 1e6:.1f} MB in {sum(p.is_file() for p in root.rglob('*'))} files |",
        f"| packed (.tar.gz) | {packed.stat().st_size / 1e6:.1f} MB |",
        f"| SHA-256 | `{digest}` |",
        "",
    ]
    print("\n".join(lines))
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")


def size(path: Path) -> int:
    return sum(p.lstat().st_size for p in path.rglob("*") if p.is_file() and not p.is_symlink())


def remove(path: Path) -> None:
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    else:
        path.unlink(missing_ok=True)


def remove_empty_directories(root: Path) -> None:
    for path in sorted((p for p in root.rglob("*") if p.is_dir()), reverse=True):
        if not any(path.iterdir()):
            path.rmdir()


if __name__ == "__main__":
    main()
