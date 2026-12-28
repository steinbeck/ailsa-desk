"""How far do shiftpred's predictions deviate from measurements when the structure is right?

    python tools/chem-evaluation/usual.py nmrshiftdb2withsignals.sd --jobs 24 \\
        --nmrexp NMRexp_10to24_1_1004.parquet --write python/ailsa_desk_chem/usual.json

Right structures are the measured, completely assigned spectra of nmrshiftdb2 whose scaffold shiftpred did not
see in training (see tiers.py), without stereochemistry, as a structure generator delivers them. Errors in the
database are not removed: sorting out records because they deviate would make the ranges too narrow.

The script prints
1. how often the measured shift lies in the model's 90 % interval,
2. the quantiles of the deviation per kind of carbon and of the mean deviation per structure,
3. how often the two hints of the application appear for right and for wrong candidates. For this the data are
   divided into halves without common scaffolds, and each half is judged with the quantiles of the other.
   Wrong candidates are the best ranked rivals from tiers.py.
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import random
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from rdkit import Chem
from shiftpred.chem import carbon_class, murcko_scaffold
from shiftpred.graph import HeavyGraph

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tiers  # noqa: E402  (also makes ailsa_desk_chem importable)

from ailsa_desk_chem import scoring  # noqa: E402
from ailsa_desk_chem.c13 import predictor  # noqa: E402
from ailsa_desk_chem.usual import Usual, hybridisation  # noqa: E402

LEVELS = (50, 90, 95, 99)
SIZES = (1, 6, 10)  # structures with 1 to 5, 6 to 9, and 10 or more carbons
FEWEST_CARBONS = 100  # a kind of carbon with fewer examples gets no entry


def compare(case: dict, count: int) -> dict:
    """Deviations of the right structure and of the rival that ranks best."""
    truth = Chem.MolFromMolBlock(case["molblock"])
    mols = [truth, *tiers.rivals(truth, count, random.Random(case["id"]))]
    model = predictor()
    shifts = case.get("shifts")
    if shifts:
        peaks = [(s, truth.GetAtomWithIdx(a).GetTotalNumHs()) for a, s in shifts.items()]
    else:
        peaks = [(s, None) for s in case["lines"]]
    evidence, tables = [], []
    predictions = model.predict([HeavyGraph.from_rdkit(m) for m in mols], case.get("solvent"))
    for mol, prediction in zip(mols, predictions, strict=True):
        atoms = tiers.carbon_atoms(mol)
        kinds = [carbon_class(a) for a in atoms]
        terms = [
            (*prediction[a.GetIdx()][:2], a.GetTotalNumHs(), model.class_sigma(k))
            for a, k in zip(atoms, kinds, strict=True)
        ]
        pairs = scoring.pair(peaks, terms)
        evidence.append(scoring.log_evidence(peaks, terms, pairs, model.scoring_params))
        rows = []
        for i, j in pairs:
            atom, (shift, sigma, status, support) = atoms[j], prediction[atoms[j].GetIdx()]
            given = shifts[atom.GetIdx()] if shifts else peaks[i][0]
            low, high = model.interval(kinds[j], support, shift, sigma)
            rows.append(
                {
                    "kind": [hybridisation(atom), status],
                    "h": atom.GetTotalNumHs(),
                    "deviation": abs(shift - given),
                    # with the numbering that suits the candidate best
                    "smallest": abs(shift - peaks[i][0]),
                    "inside90": low <= given <= high,
                }
            )
        tables.append(rows)
    result = {
        "half": hashlib.sha256((murcko_scaffold(truth) or Chem.MolToSmiles(truth)).encode()).digest()[0] % 2,
        "right": tables[0],
    }
    if len(mols) > 10:
        rival = 1 + int(np.argmax(evidence[1:]))
        result["rival"] = tables[rival]
        result["right first"] = evidence[0] > evidence[rival]
    return result


def size(carbons: int) -> int:
    return max(s for s in SIZES if s <= carbons)


def quantiles(values: list[float], digits: int = 2) -> dict[str, float]:
    return {str(level): round(float(np.quantile(values, level / 100)), digits) for level in LEVELS}


def table(results: list[dict]) -> dict:
    """The content of usual.json, apart from its description."""
    kinds = collections.defaultdict(list)
    for r in results:
        for row in r["right"]:
            kinds[tuple(row["kind"])].append(row["deviation"])
    atoms = [
        {"hybridisation": h, "status": s, "carbons": len(v), "deviation": quantiles(v)}
        for (h, s), v in sorted(kinds.items())
        if len(v) >= FEWEST_CARBONS
    ]
    limit = {(a["hybridisation"], a["status"]): a["deviation"]["95"] for a in atoms}
    structures = []
    for start in SIZES:
        chosen = [r["right"] for r in results if size(len(r["right"])) == start]
        outside = [np.mean([row["deviation"] > limit[tuple(row["kind"])] for row in rows]) for rows in chosen]
        structures.append(
            {
                "carbons_from": start,
                "structures": len(chosen),
                "mae": quantiles([np.mean([row["deviation"] for row in rows]) for rows in chosen]),
                "share_outside": quantiles(outside, 3),
            }
        )
    return {"atoms": atoms, "structures": structures}


def hints(results: list[dict], tables: list[Usual], which: str, value: str) -> str:
    """Share of structures for which the application would show its hints."""
    any_outside, many_outside, large_mean, carbons = [], [], [], []
    for r in results:
        judge, rows = tables[r["half"]], r[which]
        limits = [judge._atoms.get(tuple(row["kind"])) for row in rows]
        outside = [x is not None and row[value] > x for row, x in zip(rows, limits, strict=True)]
        mae95, outside95 = judge.structure(len(rows))
        carbons += outside
        any_outside.append(sum(outside) > 0)
        many_outside.append(sum(outside) > outside95)
        large_mean.append(np.mean([row[value] for row in rows]) > mae95)
    either = np.logical_or(many_outside, large_mean)
    parts = (carbons, any_outside, many_outside, large_mean, either)
    return f"{len(results):5d} | " + " | ".join(f"{100 * np.mean(x):5.1f} %" for x in parts)


def print_intervals(results: list[dict]) -> None:
    rows = [row for r in results for row in r["right"]]
    print(f"\n{len(results)} right structures, {len(rows)} carbons: measured shift in interval90")
    groups = {
        "all": lambda row: "",
        "status": lambda row: row["kind"][1],
        "hybridisation": lambda row: row["kind"][0],
        "hybridisation and hydrogens": lambda row: f"{row['kind'][0]}, {row['h']} H",
        "hybridisation and status": lambda row: ", ".join(row["kind"]),
    }
    for title, key in groups.items():
        found = collections.defaultdict(list)
        for row in rows:
            found[key(row)].append(row)
        for name, members in sorted(found.items()):
            inside = 100 * np.mean([m["inside90"] for m in members])
            q = quantiles([m["deviation"] for m in members])
            print(f"  {title:28} {name:24} n={len(members):6d}  {inside:5.1f} %  deviation {q}")
    large = [r["right"] for r in results if len(r["right"]) >= 10]
    missed = np.array([np.mean([not row["inside90"] for row in rows]) for rows in large])
    print(
        f"  structures with 10 or more carbons: 40 % or more of them outside in {100 * np.mean(missed >= 0.4):.1f} %"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("spectra", type=Path)
    parser.add_argument("--nmrexp", type=Path, help="peak lists of 2024 as an independent check")
    parser.add_argument("--rivals", type=int, default=200)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--write", type=Path)
    args = parser.parse_args()
    with ProcessPoolExecutor(args.jobs) as pool:
        cases = tiers.nmrshiftdb2_cases(args.spectra, (4, 60))
        results = list(pool.map(compare, cases, [args.rivals] * len(cases), chunksize=4))
        others = []
        if args.nmrexp:
            others = tiers.nmrexp_cases(args.nmrexp, (10, 60))
            random.Random(0).shuffle(others)
            others = list(pool.map(compare, others[:1400], [args.rivals] * 1400, chunksize=4))
    print_intervals(results)

    model = predictor().info
    # tables[h] judges half h and was made from the other half
    tables = [Usual({"model": model, **table([r for r in results if r["half"] != h])}) for h in (0, 1)]
    print(
        "\nstructures | carbons outside | 1 or more outside | more than usual outside | mean too large | either"
    )
    ranked = [r for r in results if "rival" in r]
    groups = [
        ("right structures", results, "right"),
        ("right structures on rank 1", [r for r in ranked if r["right first"]], "right"),
        ("wrong structures on rank 1", [r for r in ranked if not r["right first"]], "rival"),
        ("best wrong one, right one absent", ranked, "rival"),
    ]
    for name, chosen, which in groups:
        print(f"{name:34} {hints(chosen, tables, which, 'deviation')}")
        if which == "rival":
            print(f"{'  numbered as favourably as possible':34} {hints(chosen, tables, which, 'smallest')}")
    if others:
        for r in others:
            r["half"] = 0
        final = [Usual({"model": model, **table(results)})]
        print(f"{'2024 literature, right structures':34} {hints(others, final, 'right', 'smallest')}")
        rivals = [r for r in others if "rival" in r]
        print(f"{'2024 literature, best wrong one':34} {hints(rivals, final, 'rival', 'smallest')}")

    if args.write:
        source = {
            "name": "nmrshiftdb2",
            "url": "https://nmrshiftdb.nmr.uni-koeln.de",
            "file": args.spectra.name,
            "sha256": hashlib.sha256(args.spectra.read_bytes()).hexdigest(),
            "licence": "nmrshiftdb2 open content licence",
            "selection": "measured 13C spectra with all carbons assigned, 4 to 60 heavy atoms, neutral, one per "
            "constitution, scaffold in the test part of shiftpred's split",
            "structures": len(results),
            "carbons": sum(len(r["right"]) for r in results),
        }
        content = {
            "about": "Quantiles (percent: ppm) of the deviation between predicted and measured 13C shifts of right "
            "structures; share_outside is the share of carbons beyond the 95 % value of their kind",
            "made_by": "tools/chem-evaluation/usual.py",
            "source": source,
            "model": {k: model[k] for k in ("name", "version", "sha256")},
            **table(results),
        }
        args.write.write_text(json.dumps(content, indent=2) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
