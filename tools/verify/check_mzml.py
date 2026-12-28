#!/usr/bin/env python3
"""Compare the mzML reader with pyteomics and pymzML: every point of every spectrum.

    python tools/verify/check_mzml.py <path of the example program `mzml`> <path of `dump`> <mzML files or folders ...>

`dump` gives the overviews (sum spectrum, base peak chromatogram), which are recomputed here from pyteomics.
"""
import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
import pymzml
from pyteomics import mzml

UNITS = {"minute": 60.0, "second": 1.0}


def close(a, b, relative=1e-6):
    return a is None and b is None or a is not None and b is not None and abs(a - b) <= relative * max(abs(a), abs(b), 1e-300)


def seconds(spectrum):
    value = spectrum["scanList"]["scan"][0].get("scan start time") if "scanList" in spectrum else None
    return None if value is None else float(value) * UNITS[getattr(value, "unit_info", None) or "minute"]


def check(program, dump, file):
    problems, note = [], ""
    with tempfile.TemporaryDirectory() as folder:
        started = time.time()
        done = subprocess.run([program, file, Path(folder, "points")], capture_output=True, text=True)
        ours_s = time.time() - started
        if done.returncode:
            return [done.stderr.strip()], 0, 0, ""
        head, *lines = map(json.loads, done.stdout.splitlines())
        points = np.fromfile(Path(folder, "points"), dtype="<f8")
        overviews = {}
        subprocess.run([dump, file, folder], capture_output=True, check=True)
        for meta in Path(folder).glob("*.json"):
            data = json.loads(meta.read_text())
            if "error" in data and data["error"]["kind"] in ("unsupported", "malformed") and not lines:
                note = data["error"]["message"] + ", "
            elif "error" in data:
                problems.append(f"{data['find']['part']}: {data['error']['message']}")
            if "error" in data:
                continue
            numbers = np.fromfile(meta.with_suffix(".f64"), dtype="<f8")
            overviews[data["find"]["part"]] = (numbers[len(numbers) // 2:], numbers[:len(numbers) // 2])

    at = total = 0
    survey, mass = [], []
    with mzml.MzML(str(file), use_index=False) as reference:
        for n, theirs in enumerate(reference):
            if n >= len(lines):
                problems.append(f"only {len(lines)} spectra")
                break
            info, count = lines[n]["info"], lines[n]["points"]
            x, y = points[at:at + count], points[at + count:at + 2 * count]
            at += 2 * count
            total += count
            mz = np.asarray(theirs.get("m/z array", theirs.get("wavelength array", [])), dtype=float)
            intensity = np.asarray(theirs.get("intensity array", []), dtype=float)
            order = np.argsort(mz, kind="stable")
            mz, intensity = mz[order], intensity[order]
            where = f"spectrum {n + 1}"
            if len(mz) != count or not np.allclose(x, mz, rtol=1e-9, atol=0) or not np.allclose(y, intensity, rtol=1e-6, atol=0):
                problems.append(f"{where}: points differ ({count}, {len(mz)})")
            precursors = [(p["selected ion m/z"], p.get("charge state")) for q in theirs.get("precursorList", {}).get("precursor", [])
                          for p in q.get("selectedIonList", {}).get("selectedIon", []) if "selected ion m/z" in p]
            claims = [("id", info["id"], theirs["id"]), ("level", info["ms_level"], theirs.get("ms level")),
                     ("polarity", info["polarity"], "positive" if "positive scan" in theirs else "negative" if "negative scan" in theirs else None),
                     ("centroided", info["centroided"], True if "centroid spectrum" in theirs else False if "profile spectrum" in theirs else None),
                     ("precursors", [(p["mz"], p["charge"]) for p in info["precursors"]], precursors)]
            problems += [f"{where}: {what} {a} {b}" for what, a, b in claims if a != b]
            if not close(info["retention_s"], seconds(theirs)):
                problems.append(f"{where}: time {info['retention_s']} {seconds(theirs)}")
            mass.append((theirs.get("ms level"), seconds(theirs), mz, intensity, theirs.get("base peak intensity")))
    if len(lines) != len(mass):
        problems.append(f"{len(lines)} spectra, pyteomics {len(mass)}")

    # The second reader, on the plain facts.
    reference = pymzml.run.Reader(str(file))
    for n, theirs in enumerate(reference):
        if n < len(lines) and theirs.ms_level is not None:
            info = lines[n]["info"]
            count = lines[n]["points"]
            if theirs.ms_level != info["ms_level"] or len(theirs.mz) != count:
                problems.append(f"spectrum {n + 1}: pymzML says level {theirs.ms_level}, {len(theirs.mz)} points")

    level = min((m[0] for m in mass if m[0]), default=None)
    survey = [m for m in mass if m[0] == level]
    if "base peak chromatogram" in overviews:
        x, y = overviews["base peak chromatogram"]
        want = [(m[1], float(m[4]) if m[4] is not None else float(m[3].max(initial=0))) for m in survey if m[1] is not None]
        want.sort(key=lambda point: point[0])
        if len(x) != len(want) or not np.allclose(np.column_stack([x, y]), np.array(want), rtol=1e-6):
            problems.append("base peak chromatogram differs")
    if "sum spectrum" in overviews:
        x, y = overviews["sum spectrum"]
        # The sum covers m/z 1 to 100000, as its remark says.
        inside = [(m[2] >= 1) & (m[2] <= 1e5) for m in survey]
        survey = [(*m[:2], m[2][i], m[3][i]) for m, i in zip(survey, inside, strict=True)]
        everything = sum(float(m[3].sum()) for m in survey)
        weighted = sum(float((m[2] * m[3]).sum()) for m in survey)
        if not close(float(y.sum()), everything) or not close(float((x * y).sum()), weighted):
            problems.append(f"sum spectrum differs: {y.sum()} {everything}")
        # No point has moved further than the stated 10 ppm.
        every = np.unique(np.concatenate([m[2][m[3] > 0] for m in survey]))
        place = np.clip(np.searchsorted(every, x), 1, len(every) - 1)
        nearest = np.minimum(abs(every[place] - x), abs(every[place - 1] - x))
        if len(every) > 1 and (nearest / x).max() > 1e-5:
            problems.append("a point of the sum spectrum lies apart from all measured points")
    facts = f"{note}{head['instrument']}, contents in {head['seconds']:.2f} s, everything in {ours_s:.1f} s"
    return problems, len(mass), total, facts


def main():
    program, dump, *paths = sys.argv[1:]
    files = [f for p in map(Path, paths) for f in (sorted([*p.rglob("*.mzML"), *p.rglob("*.mzml")]) if p.is_dir() else [p])]
    failures = 0
    for file in files:
        problems, spectra, points, facts = check(program, dump, file)
        failures += bool(problems)
        print(f"{'FAIL' if problems else 'ok  '} {file.name[:60]}: {spectra} spectra, {points} points, {facts}")
        for problem in problems[:5]:
            print("     ", problem[:300])
    print(f"{len(files) - failures} of {len(files)} files agree")
    sys.exit(failures > 0)


if __name__ == "__main__":
    main()
