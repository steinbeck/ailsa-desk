#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Build the structure engines (LSD, Surge) as stand-alone programs and pack them.

    engines.py fetch  --target T            download and verify the pinned archives
    engines.py build  --target T            compile for T (must run on T) into WORK/stage-T
    engines.py pack   --target T --out DIR  write DIR/engines-T.tar.gz
    engines.py source --out DIR             write the source archive that goes with the LSD programs

Targets: macos-arm64, windows-x86_64, linux-x86_64. Standard library only, Python 3.9 or later.
All versions, addresses and checksums are in third_party/engines.lock.json. The upstream sources are
compiled unchanged; see third_party/lsd/README.md and third_party/surge/README.md.
"""
import argparse
import gzip
import hashlib
import http.client
import io
import json
import os
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LOCK = json.loads((ROOT / "third_party/engines.lock.json").read_text(encoding="utf-8"))
COMPAT = ROOT / "third_party/windows-compat"
TARGETS = ("macos-arm64", "windows-x86_64", "linux-x86_64")

# LSD is C89-era code. It relies on wrapping integers and writes one array with 1-based second indices
# (LsdSrc/lsd.c, `essai`), so optimisations that build on undefined behaviour stay off.
LSD_CFLAGS = ["-std=gnu89", "-O2", "-fwrapv", "-fno-strict-aliasing", "-ffp-contract=off", "-w"]
SURGE_CFLAGS = ["-std=gnu11", "-O3", "-w"]
SURGE_DEFINES = [
    "-DWORDSIZE=64", "-DMAXN=WORDSIZE", "-DOUTPROC=surgeproc", "-DPREPRUNE=surgepreprune",
    "-DPRUNE=surgeprune", "-DGENG_MAIN=geng_main",
]
NAUTY_FILES = [
    "nauty.c", "nautil.c", "nausparse.c", "naugraph.c", "schreier.c", "naurng.c", "gtools.c",
    "naututil.c", "nautinv.c", "gutil1.c", "gutil2.c", "gtnauty.c", "naugroup.c",
]


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def fetch_one(entry, folder):
    """Return the verified archive, downloading it if it is not there yet."""
    target = folder / entry["file"]
    if target.exists() and sha256(target) == entry["sha256"]:
        return target
    folder.mkdir(parents=True, exist_ok=True)
    problems = []
    for pause in (0, 5, 20, 60):  # servers are busy at times: go round all addresses again, more slowly
        time.sleep(pause)
        for url in entry["urls"]:
            try:
                request = urllib.request.Request(url, headers={"User-Agent": "engine-build"})
                with urllib.request.urlopen(request, timeout=120) as reply, open(target, "wb") as handle:
                    shutil.copyfileobj(reply, handle)
            except (OSError, http.client.HTTPException) as problem:
                problems.append(f"{url}: {problem}")
                continue
            found = sha256(target)
            if found == entry["sha256"]:
                return target
            target.unlink()
            problems.append(f"{url}: SHA-256 is {found}, expected {entry['sha256']}")
    raise SystemExit("download failed\n  " + "\n  ".join(problems))


def fetch(work, target):
    folder = work / "downloads"
    archives = {name: fetch_one(entry, folder) for name, entry in LOCK["sources"].items()}
    toolchain = LOCK["toolchains"].get(target, {})
    if "file" in toolchain:
        archives["toolchain"] = fetch_one(toolchain, folder)
    return archives


def unpack(archive, folder):
    """Unpack a tar.gz with a single top folder and return that folder."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    with tarfile.open(archive) as tar:
        for member in tar.getmembers():
            parts = Path(member.name).parts
            if member.name.startswith(("/", "\\")) or ".." in parts or not (member.isfile() or member.isdir()):
                raise SystemExit(f"unexpected entry in {archive.name}: {member.name}")
        tar.extractall(folder)
    (top,) = [entry for entry in folder.iterdir() if entry.is_dir()]
    return top


def run(command, cwd=None, env=None):
    command = [str(part) for part in command]
    shown = " ".join(command)
    print("+", shown if len(shown) < 400 else shown[:400] + " ...", flush=True)
    subprocess.run(command, cwd=cwd, env=env, check=True)


class Toolchain:
    """Compiler, common flags and resource objects for one target."""

    def __init__(self, target, work, archives):
        self.target, self.exe, self.env = target, "", dict(os.environ)
        self.cflags, self.ldflags, self.extra_objects = [], [], []
        self.shell = "sh"
        self.licenses = {}
        if target == "macos-arm64":
            self.cc = "clang"
            minimum = f"-mmacosx-version-min={LOCK['toolchains'][target]['deployment_target']}"
            self.cflags = ["-arch", "arm64", minimum]
            self.ldflags = ["-arch", "arm64", minimum, "-Wl,-x"]
        elif target == "linux-x86_64":
            self.cc = "gcc"
            self.ldflags = ["-s"]
        else:
            self.exe = ".exe"
            base = work / "toolchain" / "mingw64"
            if not (base / "bin/gcc.exe").exists():
                run(["7z", "x", "-y", "-bso0", "-bsp0", f"-o{work / 'toolchain'}", archives["toolchain"]])
            self.cc = base / "bin/gcc.exe"
            self.env["PATH"] = str(base / "bin") + os.pathsep + self.env["PATH"]
            # 16 MiB stack: more than the 8 MiB the programs get on macOS and Linux (the default here is 2).
            # No link time in the file, so that the same recipe gives the same bytes.
            self.ldflags = ["-static", "-s", "-Wl,--stack,16777216", "-Wl,--no-insert-timestamp"]
            self.shell = Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Git/bin/bash.exe"
            self.licenses["mingw-w64-runtime.txt"] = base / "licenses/mingw-w64/COPYING.MinGW-w64-runtime.txt"
            objects = work / "compat"
            objects.mkdir(parents=True, exist_ok=True)
            run([base / "bin/windres.exe", "-i", "engine.rc", "-o", objects / "engine_rc.o"], cwd=COMPAT, env=self.env)
            run([self.cc, "-O2", "-c", COMPAT / "binary_mode.c", "-o", objects / "binary_mode.o"], env=self.env)
            self.extra_objects = [objects / "engine_rc.o", objects / "binary_mode.o"]

    def version(self):
        text = subprocess.run([str(self.cc), "--version"], env=self.env, check=True, capture_output=True, text=True).stdout
        return text.splitlines()[0].strip()

    def program(self, output, sources, flags, libs=(), cwd=None):
        """Compile and link one program from C files; return the flags for the record."""
        output.parent.mkdir(parents=True, exist_ok=True)
        run([self.cc, *flags, *self.cflags, "-o", output, *sources, *self.extra_objects, *self.ldflags, *libs],
            cwd=cwd, env=self.env)
        return {"cflags": [*flags, *self.cflags], "ldflags": [*self.ldflags, *libs]}


def recipe_hash():
    """One hash over everything in this repository that determines the binaries."""
    digest = hashlib.sha256()
    files = [ROOT / "third_party/engines.lock.json", Path(__file__).resolve(), *sorted(COMPAT.iterdir())]
    for path in files:
        digest.update(path.name.encode() + b"\0" + path.read_bytes().replace(b"\r\n", b"\n") + b"\0")
    return digest.hexdigest()


def build(work, target):
    archives = fetch(work, target)
    tools = Toolchain(target, work, archives)
    stage = work / f"stage-{target}"
    shutil.rmtree(stage, ignore_errors=True)
    binaries, licenses = stage / "bin", stage / "licenses"
    binaries.mkdir(parents=True)
    licenses.mkdir()

    lsd = unpack(archives["lsd"], work / "src-lsd")
    lsd_sources = [
        path.relative_to(lsd)
        for folder in ("LsdSrc", "LsdSrc/Uniciter", "LsdSrc/Inchizer")
        for path in sorted((lsd / folder).glob("*.c"))
        if path.name != "demo.c"
    ]
    outlsd_sources = [Path("OutlsdSrc") / name for name in ("outlsd.c", "smiles.c", "jacobi.c", "matutil.c")]
    lsd_flags = tools.program(binaries / f"lsd{tools.exe}", lsd_sources, LSD_CFLAGS, ["-lm"], cwd=lsd)
    tools.program(binaries / f"outlsd{tools.exe}", outlsd_sources, LSD_CFLAGS, ["-lm"], cwd=lsd)
    shutil.copytree(lsd / "Filters", stage / "share/lsd/Filters")
    shutil.copy(lsd / "license.txt", licenses / "LSD-GPL-2.0.txt")

    surge = unpack(archives["surge"], work / "src-surge")
    nauty = unpack(archives["nauty"], work / "src-nauty")
    configure = dict(tools.env, CC=str(tools.cc).replace("\\", "/"), CFLAGS=" ".join(["-O2", *tools.cflags]))
    run([tools.shell, "./configure", "--enable-generic", "--disable-shared", "--quiet"], cwd=nauty, env=configure)
    surge_sources = [surge / "src" / name for name in ("surge.c", "geng.c", "planarity.c")]
    surge_flags = tools.program(
        binaries / f"surge{tools.exe}",
        [*surge_sources, *(nauty / name for name in NAUTY_FILES)],
        [*SURGE_CFLAGS, *SURGE_DEFINES, "-I", nauty],
    )
    surge_flags["cflags"] = [flag if flag != nauty else "<nauty>" for flag in surge_flags["cflags"]]
    shutil.copy(surge / "LICENSE", licenses / "Apache-2.0.txt")
    shutil.copy(surge / "COPYRIGHT", licenses / "surge-COPYRIGHT.txt")
    shutil.copy(nauty / "COPYRIGHT", licenses / "nauty-COPYRIGHT.txt")
    for name, path in tools.licenses.items():
        shutil.copy(path, licenses / name)

    def described(name):
        entry = LOCK["sources"][name]
        return {key: entry[key] for key in ("name", "version", "license", "homepage", "urls", "sha256")}

    def files(*names):
        return [{"path": f"bin/{n}{tools.exe}", "sha256": sha256(binaries / f"{n}{tools.exe}")} for n in names]

    record = {
        "schema": 1,
        "target": target,
        "recipe_sha256": recipe_hash(),
        "compiler": tools.version(),
        "toolchain": LOCK["toolchains"][target],
        "engines": [
            {**described("lsd"), "files": files("lsd", "outlsd"), "data": "share/lsd/Filters", "patches": [],
             "source_archive": f"lsd-{LOCK['sources']['lsd']['version']}-corresponding-source.tar.gz", **lsd_flags},
            {**described("surge"), "files": files("surge"), "patches": [], "links": [described("nauty")], **surge_flags},
        ],
    }
    (stage / "SOURCES.json").write_text(json.dumps(record, indent=2, default=str) + "\n", encoding="utf-8", newline="\n")
    return stage


def add_bytes(tar, name, data, mode=0o644):
    info = tarfile.TarInfo(name)
    info.size, info.mode, info.mtime = len(data), mode, 0
    tar.addfile(info, io.BytesIO(data))


def write_tar(path, entries):
    """Write a reproducible tar.gz: sorted names, no times, no owners."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "wb") as raw, gzip.GzipFile("", "wb", mtime=0, fileobj=raw) as packed:
        with tarfile.open(fileobj=packed, mode="w", format=tarfile.PAX_FORMAT) as tar:
            for name, data, mode in sorted(entries):
                add_bytes(tar, name, data, mode)
    print(f"{path.name}: {path.stat().st_size} bytes, sha256 {sha256(path)}")


def pack(work, target, out):
    stage = work / f"stage-{target}"
    entries = [
        (path.relative_to(stage).as_posix(), path.read_bytes(), 0o755 if path.parent.name == "bin" else 0o644)
        for path in stage.rglob("*") if path.is_file()
    ]
    write_tar(out / f"engines-{target}.tar.gz", entries)


def source(work, out):
    """The complete corresponding source of the LSD programs, as GPL v2 section 3(a) asks for."""
    entry = LOCK["sources"]["lsd"]
    archive = fetch_one(entry, work / "downloads")
    top = f"lsd-{entry['version']}-corresponding-source"
    entries = [(f"{top}/{entry['file']}", archive.read_bytes(), 0o644)]
    for name in (
        "third_party/engines.lock.json", "third_party/lsd/README.md", "tools/engines/engines.py",
        "tools/engines/build.sh", ".github/workflows/engines.yml", "LICENSE",
        *(path.relative_to(ROOT).as_posix() for path in COMPAT.iterdir()),
    ):
        data = (ROOT / name).read_bytes().replace(b"\r\n", b"\n")
        entries.append((f"{top}/recipe/{name}", data, 0o755 if name.endswith((".sh", ".py")) else 0o644))
    entries.append((f"{top}/BUILD.md", (ROOT / "third_party/lsd/README.md").read_bytes().replace(b"\r\n", b"\n"), 0o644))
    write_tar(out / f"{top}.tar.gz", entries)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("step", choices=("fetch", "build", "pack", "source"))
    parser.add_argument("--target", choices=TARGETS)
    parser.add_argument("--work", type=Path, default=ROOT / "target/engines", help="scratch folder")
    parser.add_argument("--out", type=Path, default=ROOT / "target/engines/dist")
    args = parser.parse_args()
    work, out = args.work.resolve(), args.out.resolve()
    if args.step != "source" and not args.target:
        parser.error("--target is required")
    if args.step == "fetch":
        for name, path in fetch(work, args.target).items():
            print(f"{name}: {path.name} verified")
    elif args.step == "build":
        build(work, args.target)
    elif args.step == "pack":
        pack(work, args.target, out)
    else:
        source(work, out)


if __name__ == "__main__":
    sys.exit(main())
