#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Fuzzing: made-up input for everything that reads what others wrote.

    python3 tools/fuzz.py run jcamp --seconds 600       # goes on from the corpus and the seeds; exit code 1 if it finds something
    python3 tools/fuzz.py run all --seconds 60
    python3 tools/fuzz.py keep jcamp                    # reduces what was found to the inputs that matter, and packs it
    cargo test --release --manifest-path fuzz/Cargo.toml    # replays every corpus with an ordinary compiler

Needs `cargo-fuzz` and a nightly compiler (`cargo install cargo-fuzz`, `rustup toolchain install nightly`). The corpus of a
target is `fuzz/corpus/<target>.zip`; it grew from the samples in `crates/*/tests/data`, which are named there with their
sources, and from requests written in this file. Work in progress and findings are in `fuzz/work/<target>`.
"""

import argparse
import io
import json
import os
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FUZZ = ROOT / "fuzz"
WORK = Path(os.environ.get("FUZZ_WORK", FUZZ / "work"))
SAMPLES = ROOT / "crates/spectro-io/tests/data"
PROJECTS = ROOT / "crates/desk-core/tests/data"
TOOLCHAIN = os.environ.get("FUZZ_TOOLCHAIN", "nightly")
TARGETS = sorted(p.stem for p in (FUZZ / "fuzz_targets").glob("*.rs"))
# Longest input, in bytes. Longer ones only cost time.
LONGEST = {"archive": 16384, "bruker": 32768, "project": 65536, "requests": 8192, "frames": 2048}
SEPARATOR = b"\n--\n"


def joined(folder: Path, names: list[str]) -> bytes:
    return SEPARATOR.join((folder / n).read_bytes() if (folder / n).is_file() else b"" for n in names)


def zipped(files: dict[str, bytes]) -> bytes:
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, content in files.items():
            archive.writestr(name, content)
    return out.getvalue()


def request_seeds() -> list[bytes]:
    """The commands of the sample project, one at a time and all together, and a question to each method that takes none of
    the paths and services that are left out."""
    seeds = []
    commands = []
    for sample in sorted(PROJECTS.glob("*.ailsadesk")):
        import sqlite3

        db = sqlite3.connect(f"file:{sample}?immutable=1", uri=True)
        for (entry,) in db.execute("SELECT entry FROM journal ORDER BY step"):
            step = json.loads(entry)
            commands.append({"id": 1, "method": "run", "params": {"command": step["command"], "why": step["why"]}})
        db.close()
    questions = [
        ("undo", None), ("redo", None), ("withdraw", {"step": 4}), ("journal", {"after": 2, "limit": 3}), ("snapshot", None),
        ("journal.about", {"ids": ["a1", "p2"]}), ("journal.state", {"after": 5}), ("hints", None), ("checks", {}),
        ("candidates", {"most": 5}), ("conclusion.draft", {}), ("what_if", {"links": ["l1"]}), ("blame", None),
        ("spectrum.data", {"spectrum": "s1"}), ("spectrum.scans", {"spectrum": "s1"}), ("spectrum.resolution", {"spectrum": "s1"}),
        ("peaks.preview", {"spectrum": "s1", "min_snr": 5}), ("reference.signals", {"nucleus": "13C"}), ("formula.ions", None),
        ("formula.suggest", {"mz": 151.1117, "ion": "[M+H]+", "tolerance_ppm": 5, "most": 20}), ("report", None),
        ("journal_text", {"style": "acs", "positions": True}), ("engine.record", {"run": "r1"}), ("lsd.input", None),
        ("import.report", {"source": "f1"}), ("settings.get", None), ("settings.set", {"language": "de"}), ("conditions", None),
        ("conditions.list", None), ("engines", None), ("engine.input", {"combination": 0}), ("lsd.check", {"text": "MULT 1 C 2 0\nEXIT"}),
        ("diagnostics.report", {"window": {"system": "x"}}), ("diagnostics.note", {"text": "x"}), ("hello", None), ("projects", None),
        ("picture", {"wish": {"spectrum": "s1", "width": 300, "height": 200}, "format": "svg"}), ("lookup.read", {"text": "C6H6 128.5"}),
    ]  # fmt: skip
    asked = [{"id": 1, "method": m, "params": p} for m, p in questions]
    lines = [json.dumps(r, ensure_ascii=False).encode() for r in commands + asked]
    seeds += lines
    seeds += [b"\n".join(lines[i : i + 6]) for i in range(0, len(lines), 6)]
    return seeds


def frame(message: object, data: bytes | None = None) -> bytes:
    text = json.dumps(message).encode()
    body = b"\0" + text if data is None else b"\1" + len(text).to_bytes(4, "little") + text + data
    return len(body).to_bytes(4, "little") + body


def seeds(target: str) -> list[bytes]:
    files = [p for p in sorted(SAMPLES.rglob("*")) if p.is_file()]
    if target == "archive":
        small = [p for p in files if p.stat().st_size < 6000][:12]
        one = {p.name: p.read_bytes() for p in small[:3]}
        return [zipped({p.name: p.read_bytes()}) for p in small] + [zipped(one), zipped({"../x": b"1", "a/b": b"2"}), zipped({"a": bytes(5000)})]
    if target == "bruker":
        names = ["1/acqus", "1/acqu2s", "1/pdata/1/procs", "1/pdata/1/proc2s", "1/nuslist"]
        found = []
        for acqus in sorted(SAMPLES.rglob("acqus")):
            inner = [n[2:] for n in names]
            found.append(joined(acqus.parent, inner) + bytes(range(256)))
        return found
    if target == "varian":
        return [joined(p.parent, ["procpar", "fid"]) for p in sorted(SAMPLES.rglob("procpar"))]
    if target == "frames":
        return [frame({"id": 1, "method": "hello", "params": None}), frame({"id": 2}, b"\0\1\2"), frame([]) + frame({"id": 3}), b"\xff" * 8]
    if target == "project":
        return [p.read_bytes() for p in sorted(PROJECTS.glob("*.ailsadesk"))]
    if target == "requests":
        return request_seeds()
    if target == "vendor":
        return [bytes([i]) + p.read_bytes()[:3000] for i in range(18) for p in files[:: max(1, len(files) // 6)]]
    endings = {
        "jcamp": (".dx", ".jdx", ".jcamp"), "jeol": (".jdf",), "mzml": (".mzml",), "nmredata": (".sdf",), "nmrml": (".nmrml",),
        "nmrpipe": (".ft", ".ft1", ".ft2", ".fid", ".pipe"),
    }[target]  # fmt: skip
    return [p.read_bytes() for p in files if p.name.lower().endswith(endings)]


def words(target: str) -> list[str]:
    """What libFuzzer would hardly find by itself: the names in the JSON of the requests."""
    if target != "requests":
        return []
    names: set[str] = set()

    def walk(value: object) -> None:
        if isinstance(value, dict):
            for key, inner in value.items():
                names.add(json.dumps(key))
                walk(inner)
        elif isinstance(value, list):
            for inner in value:
                walk(inner)
        elif isinstance(value, str) and len(value) < 30:
            names.add(json.dumps(value))

    for seed in request_seeds():
        for line in seed.split(b"\n"):
            walk(json.loads(line))
    return sorted(names | {"null", "true", "1e308", "-1", "18446744073709551615", "[]", "{}"})


def prepare(target: str) -> tuple[Path, Path]:
    found, given = WORK / target / "corpus", WORK / target / "seeds"
    found.mkdir(parents=True, exist_ok=True)
    given.mkdir(parents=True, exist_ok=True)
    (WORK / target / "findings").mkdir(exist_ok=True)
    for i, seed in enumerate(seeds(target)):
        (given / f"seed-{i:03}").write_bytes(seed[: LONGEST.get(target, 32768)])
    packed = FUZZ / "corpus" / f"{target}.zip"
    if packed.is_file():
        with zipfile.ZipFile(packed) as archive:
            for name in archive.namelist():
                (found / Path(name).name).write_bytes(archive.read(name))
    return found, given


def fuzz(*arguments: str) -> int:
    command = ["cargo", f"+{TOOLCHAIN}", "fuzz", *arguments]
    return subprocess.run(command, cwd=ROOT, check=False).returncode


def run(target: str, seconds: int) -> int:
    found, given = prepare(target)
    dictionary = WORK / target / "words"
    escaped = (w.replace("\\", "\\\\").replace('"', '\\"') for w in words(target))
    known = "".join(f'"{w}"\n' for w in escaped if w.isascii())
    dictionary.write_text(known, "ascii")
    return fuzz(
        "run", "--features", "fuzzing", target, str(found), str(given), "--",
        f"-max_total_time={seconds}", "-timeout=20", "-rss_limit_mb=2048", "-malloc_limit_mb=1024",
        f"-max_len={LONGEST.get(target, 32768)}", *([f"-dict={dictionary}"] if known else []), f"-artifact_prefix={WORK / target / 'findings'}/", "-print_final_stats=1", "-verbosity=0",
    )  # fmt: skip


def keep(target: str, most: int) -> int:
    """Only inputs that reach something the others do not, the small ones first, and no more than `most` bytes of them."""
    found, given = prepare(target)
    for seed in given.iterdir():
        (found / seed.name).write_bytes(seed.read_bytes())
    code = fuzz("cmin", "--features", "fuzzing", target, str(found), "--", "-timeout=20", "-rss_limit_mb=2048")
    if code:
        return code
    # What once did harm stays for ever.
    chosen = [f for f in sorted((WORK / target / "findings").iterdir()) if f.name.startswith(("crash-", "oom-", "timeout-"))]
    packed = FUZZ / "corpus" / f"{target}.zip"
    earlier = {n for n in zipfile.ZipFile(packed).namelist() if n.startswith(("crash-", "oom-", "timeout-"))} if packed.is_file() else set()
    chosen += [found / n for n in sorted(earlier - {f.name for f in chosen}) if (found / n).is_file()]
    total = 0
    for file in sorted(found.iterdir(), key=lambda p: (p.stat().st_size, p.name)):
        if file.name in {f.name for f in chosen}:
            continue
        total += file.stat().st_size
        if total > most:
            break
        chosen.append(file)
    (FUZZ / "corpus").mkdir(exist_ok=True)
    with zipfile.ZipFile(FUZZ / "corpus" / f"{target}.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for file in chosen:
            # The same time for all, so that the same inputs give the same archive. Names are checksums; their start is enough.
            name = file.name if "-" in file.name else file.name[:12]
            archive.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), file.read_bytes(), zipfile.ZIP_DEFLATED)
    print(f"{target}: {len(chosen)} of {sum(1 for _ in found.iterdir())} inputs kept, {total} bytes")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=["run", "keep"])
    parser.add_argument("target", choices=[*TARGETS, "all"])
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--most", type=int, default=200_000, help="bytes of a corpus before packing")
    given = parser.parse_args()
    failed = []
    for target in TARGETS if given.target == "all" else [given.target]:
        code = run(target, given.seconds) if given.what == "run" else keep(target, given.most)
        if code:
            failed.append(target)
    if failed:
        print(f"findings or failures: {', '.join(failed)}", file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
