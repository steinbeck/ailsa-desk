#!/usr/bin/env python3
"""Compares the search for known compounds with `ailsa dereplicate`, and makes the test data of crates/lookup.

Needs an environment in which AILSA can be imported (https://github.com/steinbeck/ailsa).

  against_ailsa.py extract  <database> <folder>   compounds.tsv: some compounds of COCONUT (CC0) and invented ones
  against_ailsa.py build    <compounds.tsv> <database>     a small database from them
  against_ailsa.py queries  <database> <file> [n]   queries drawn from a database, with noise, gaps and impurities;
                                                  every n-th one without a formula
  against_ailsa.py expect   <database> <queries> <file>    what AILSA answers
  against_ailsa.py command  <database> <queries> <file> <formulas> <13C experiment (Bruker)>...
                                                  the same from the command `ailsa dereplicate c13` itself, with the peaks
                                                  it picks; formulas separated by commas, each tried with each spectrum
  against_ailsa.py compare  <expected> <answers>  answers: output of `cargo run -p lookup --example search`
"""

from __future__ import annotations

import json
import random
import sqlite3
import subprocess
import sys
from pathlib import Path

# Formulas of common terpenoids, phenols and alkaloids; one with a charge, one with compounds that have no shifts.
FORMULAS = ["C10H14O", "C10H16O", "C8H10N4O2", "C15H10O6", "C9H8O4", "C20H18NO4+", "C15H24", "C6H12O6", "H2O"]
PER_FORMULA = 45
COLUMNS = "id, name, smiles, formula, formula_normalized, inchi, inchi_key, carbon_count, source"
MOST = 20


def connect(path: str) -> sqlite3.Connection:
    return sqlite3.connect(f"file:{Path(path).resolve()}?mode=ro&immutable=1", uri=True)


# Invented for the tests. The measured compounds of nmrshiftdb2 are not used, because their licence is not CC0.
INVENTED = [
    ("Invented ketone", "C10H16O", [214.5, 61.35, 48.2, 44.85, 40.1, 31.95, 26.4, 21.33, 17.8, 11.71]),
    ("", "C10H16O", [214.5, 61.35, 48.2, 44.85, 40.1, 31.95, 26.4, 21.33, 17.8, 11.71]),
    ("Invented phenol; with a longer name (β-form)", "C10H14O", [155.1, 138.6, 129.4, 124.265, 119.6, 113.0, 28.7, 20.8]),
    ("Invented mixture", "C6H12O6", [104.4, 95.3, 79.0, 78.95, 73.1, 72.2, 71.4, 69.6, 65.9, 60.7]),
]


def extract(database: str, folder: str) -> None:
    con = connect(database)
    lines = []
    for formula in FORMULAS:
        rows = con.execute(
            f"SELECT {COLUMNS} FROM compounds WHERE formula_normalized = ? AND source = 'coconut' ORDER BY id LIMIT ?",
            (formula, PER_FORMULA),
        ).fetchall()
        for row in rows:
            shifts = con.execute(
                "SELECT atom_index, shift_ppm, hydrogen_count, status FROM shifts WHERE compound_id = ? ORDER BY id",
                (row[0],),
            ).fetchall()
            packed = " ".join(f"{a}:{s!r}:{h}:{'u' if status != 'ok' else ''}" for a, s, h, status in shifts)
            lines.append("\t".join([*map(str, row), packed]))
    for i, (name, formula, shifts) in enumerate(INVENTED):
        packed = " ".join(f"{n}:{s!r}::" for n, s in enumerate(shifts))
        carbons = int(formula[1:].split("H")[0])
        lines.append("\t".join([str(900 + i), name, "", formula, formula, "", "", str(carbons), "nmrshiftdb", packed]))
    out = Path(folder) / "compounds.tsv"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} compounds, {out.stat().st_size} bytes")


def build(compounds: str, database: str) -> None:
    con = sqlite3.connect(database)
    con.executescript(
        """
        CREATE TABLE compounds (id INTEGER PRIMARY KEY, name TEXT, smiles TEXT, formula TEXT, formula_normalized TEXT,
            inchi TEXT, inchi_key TEXT, carbon_count INTEGER, source TEXT);
        CREATE TABLE shifts (id INTEGER PRIMARY KEY, compound_id INTEGER, atom_index INTEGER, shift_ppm REAL,
            hydrogen_count INTEGER, sigma REAL, status TEXT, support INTEGER);
        CREATE TABLE schema_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        """
    )
    for line in Path(compounds).read_text(encoding="utf-8").splitlines():
        *row, shifts = line.split("\t")
        con.execute("INSERT INTO compounds VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)", row)
        for shift in shifts.split():
            atom, ppm, hydrogens, unsure = shift.split(":")
            con.execute(
                "INSERT INTO shifts (compound_id, atom_index, shift_ppm, hydrogen_count, status) VALUES (?, ?, ?, ?, ?)",
                (int(row[0]), int(atom), float(ppm), int(hydrogens) if hydrogens else None, "low support" if unsure else "ok"),
            )
    con.commit()
    con.close()


def queries(database: str, file: str, free: str = "0") -> None:
    con = connect(database)
    rng = random.Random(20261228)
    rows = con.execute(
        "SELECT id, formula_normalized, source FROM compounds WHERE carbon_count BETWEEN 6 AND 40"
    ).fetchall()
    measured = [r for r in rows if r[2] == "nmrshiftdb"]
    predicted = [r for r in rows if r[2] == "coconut"]
    chosen = rng.sample(measured, min(12, len(measured))) + rng.sample(predicted, min(28, len(predicted)))
    made = []
    for n, (cid, formula, _) in enumerate(chosen):
        shifts = con.execute(
            "SELECT shift_ppm, hydrogen_count FROM shifts WHERE compound_id = ? ORDER BY id", (cid,)
        ).fetchall()
        if len(shifts) < 3:
            continue
        noise = [0.0, 0.05, 0.5, 1.5][n % 4]
        signals = [{"shift": round(s + rng.gauss(0, noise), 2), "hydrogens": h} for s, h in shifts]
        if n % 3 == 1:
            signals = [s for s in signals if rng.random() > 0.2] or signals
        if n % 5 == 2:
            signals += [{"shift": 77.16, "hydrogens": None}, {"shift": 29.7, "hydrogens": 2}]
        if n % 2 == 0:
            for s in signals:
                s["hydrogens"] = None
        rng.shuffle(signals)
        tolerance = [None, None, 0.3, 2.0][(n // 4) % 4]
        if int(free) and n % int(free) == int(free) - 1:
            formula = None
        made.append({"signals": signals, "formula": formula, "tolerance": tolerance, "drawn_from": cid})
    Path(file).write_text(json.dumps(made, indent=1) + "\n", encoding="utf-8")
    print(f"{len(made)} queries")


def answer(result) -> list[dict]:
    return [
        {
            "id": m.entry.nmrshiftdb_id,
            "score": m.score,
            "group": m.tie_group,
            "pairs": [[p.observed_shift, p.reference_shift] for p in m.peak_matches],
            "unmatched": m.unmatched_observed,
            "missing": sorted(m.unmatched_reference, reverse=True),
        }
        for m in result
    ]


def regroup(matcher, results: list) -> list:
    """The order of `SpectrumMatcher.match_all` for results of several calls."""
    results.sort(
        key=lambda r: (-r.score, matcher._avg_deviation(r), r.entry.name or "", str(r.entry.nmrshiftdb_id))
    )
    group, before = 0, None
    for r in results:
        key = (r.score, matcher._avg_deviation(r))
        if before is None or not matcher._same_key(before, key):
            group, before = group + 1, key
        r.tie_group = group
    return results[: MOST + 200]


def matcher_of(q: dict):
    from ailsa.dereplication.matcher import MatchingConfig, MatchMode, SpectrumMatcher

    config = MatchingConfig()
    if q["tolerance"] is not None:
        config = MatchingConfig(use_variable_tolerance=False, tolerance_ppm=q["tolerance"])
    if any(s["hydrogens"] is not None for s in q["signals"]):
        config.mode = MatchMode.DEPT_ENHANCED
    return SpectrumMatcher(config)


def without_formula(entry):
    """What differs without a formula: equal shifts count once, and the number of carbon atoms excuses nothing."""
    signals = []
    for s in entry.signals:
        if not any(o.shift == s.shift and o.hydrogen_count == s.hydrogen_count for o in signals):
            signals.append(s)
    entry.signals = signals
    entry.carbon_count = 0
    return entry


def expect(database: str, queries_file: str, file: str) -> None:
    from ailsa.database import DatabaseQueryService
    from ailsa.dereplication import DereplicationService
    from ailsa.dereplication.matcher import ObservedPeak
    from ailsa.dereplication.nmrshiftdb import HydrogenCount

    asked = json.loads(Path(queries_file).read_text(encoding="utf-8"))
    peaks = [
        [ObservedPeak(s["shift"], None if s["hydrogens"] is None else HydrogenCount(s["hydrogens"])) for s in q["signals"]]
        for q in asked
    ]
    out: list = [None] * len(asked)
    free = [n for n, q in enumerate(asked) if q["formula"] is None]
    with DatabaseQueryService(database) as loader:
        for n, q in enumerate(asked):
            if q["formula"] is not None:
                service = DereplicationService(loader, matcher_of(q))
                result = service.dereplicate_from_peaks(peaks[n], q["formula"], top_n=MOST)
                without = result.candidates_without_shifts
                out[n] = {
                    "compared": result.candidates_found - without,
                    "without_shifts": without,
                    "hits": answer(result.top_matches),
                }
        # AILSA always asks for a formula. Its matcher is given the compounds of all formulas here, one after another.
        best: dict = {n: [] for n in free}
        compared = 0
        formulas = connect(database).execute("SELECT DISTINCT formula_normalized FROM compounds") if free else []
        for (formula,) in formulas:
            entries = [without_formula(e) for e in loader.get_by_formula(formula) if e.signals]
            compared += len(entries)
            for n in free:
                best[n] += matcher_of(asked[n]).match_all(peaks[n], entries)[: MOST + 200]
                if len(best[n]) > 5000:
                    best[n] = regroup(matcher_of(asked[n]), best[n])
        for n in free:
            hits = [m for m in regroup(matcher_of(asked[n]), best[n])[:MOST] if m.matched_peaks]
            out[n] = {"compared": compared, "without_shifts": 0, "hits": answer(hits)}
    Path(file).write_text(json.dumps(out, indent=None) + "\n", encoding="utf-8")
    print(f"{len(out)} answers, {sum(len(a['hits']) for a in out)} compounds")


def command(database: str, queries_file: str, file: str, formulas: str, *spectra: str) -> None:
    from ailsa.processing import AdaptivePeakPicker
    from ailsa.readers import BrukerReader

    asked, out = [], []
    for spectrum in spectra:
        peaks = AdaptivePeakPicker.pick_peaks(BrukerReader.read_1d(spectrum), threshold=0.05).peaks
        signals = [{"shift": float(p.position), "hydrogens": None} for p in peaks]
        for formula in formulas.split(","):
            run = subprocess.run(
                ["ailsa", "dereplicate", "c13", spectrum, formula, "-d", database, "-n", str(MOST), "--format", "json"],
                capture_output=True, text=True, check=True, encoding="utf-8",
            )
            told = json.loads(run.stdout)
            assert told["observed_peaks"] == len(signals)
            asked.append({"signals": signals, "formula": formula, "tolerance": None})
            without = told["candidates_without_shifts"]
            hits = [
                {
                    "name": m["name"],
                    "score": m["score"],
                    "group": m["tie_group"],
                    "matched": m["matched_peaks"],
                    "unmatched": m["unmatched_observed"],
                    "missing": sorted(m["unmatched_reference"], reverse=True),
                }
                for m in told["top_matches"]
            ]
            out.append({"compared": told["candidates_found"] - without, "without_shifts": without, "hits": hits})
            print(f"{Path(spectrum).parent.name}, {formula}: {len(signals)} peaks, {told['candidates_found']} compounds")
    Path(queries_file).write_text(json.dumps(asked), encoding="utf-8")
    Path(file).write_text(json.dumps(out), encoding="utf-8")


def compare(expected_file: str, answers_file: str) -> None:
    expected = json.loads(Path(expected_file).read_text(encoding="utf-8"))
    answers = json.loads(Path(answers_file).read_text(encoding="utf-8"))
    assert len(expected) == len(answers), "different numbers of queries"
    bad = hits = 0
    for n, (e, a) in enumerate(zip(expected, answers, strict=True)):
        problems = [k for k in ("compared", "without_shifts") if e[k] != a[k]]
        # The command of AILSA tells names, not rows, and how many lines were matched, not which.
        key = "id" if all("id" in h for h in e["hits"]) else "name"
        if [h[key] for h in e["hits"]] != [h[key] for h in a["hits"]]:
            problems.append("order")
        for x, y in zip(e["hits"], a["hits"], strict=False):
            hits += 1
            lines = sorted(y["lines"], key=lambda line: line["signal"]["shift"])
            pairs = [[line["signal"]["shift"], line["reference"]["shift"]] for line in lines if line["reference"]]
            free = [line["signal"]["shift"] for line in lines if not line["reference"]]
            if abs(x["score"] - y["score"]) > 1e-12 or x["group"] != y["group"]:
                problems.append(f"score of {x[key]}")
            missing = [r["shift"] for r in y["missing"]]
            if len(x["missing"]) != len(missing):
                # Without a formula AILSA was given equal shifts once; the app also returns the others.
                missing = [s for s in dict.fromkeys(missing) if s in x["missing"]]
            # The last digit of a long number may change on its way through JSON.
            free, unmatched = ([round(f, 9) for f in shifts] for shifts in (free, x["unmatched"]))
            if x.get("pairs", pairs) != pairs or x.get("matched", len(pairs)) != len(pairs):
                problems.append(f"pairs of {x[key]}")
            if unmatched != free or x["missing"] != missing:
                problems.append(f"lines of {x[key]}")
        if problems:
            bad += 1
            print(f"query {n}: {', '.join(problems)[:300]}")
    print(f"{len(expected) - bad} of {len(expected)} queries agree ({hits} compounds compared line by line)")
    sys.exit(bad > 0)


if __name__ == "__main__":
    commands = {"extract": extract, "build": build, "queries": queries, "expect": expect, "command": command, "compare": compare}
    if len(sys.argv) < 4 or sys.argv[1] not in commands:
        sys.exit(__doc__)
    commands[sys.argv[1]](*sys.argv[2:])
