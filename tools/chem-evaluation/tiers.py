"""Does shiftpred's accurate tier rank candidate structures better than its fast tier?

    python tools/chem-evaluation/tiers.py nmrshiftdb2withsignals.sd --cases 400 --jobs 16 --output tiers.json
    python tools/chem-evaluation/tiers.py NMRexp_10to24_1_1004.parquet --cases 400 --jobs 16 --output tiers.json

Cases, none of which either tier has seen in training (the data themselves are not part of this repository):

- nmrshiftdb2 (https://nmrshiftdb.nmr.uni-koeln.de, file nmrshiftdb2withsignals.sd): measured spectra with an
  assignment for every carbon, if their scaffold belongs to the test part of shiftpred's split. The split is a
  salted hash of the scaffold and is computed again here.
- NMRexp (https://doi.org/10.5281/zenodo.17296666, CC BY 4.0; needs pyarrow): peak lists from papers that the
  American Chemical Society received in 2024; shiftpred was trained on papers up to 2022. The lists have neither
  assignments nor hydrogen counts. Used if they have as many lines as the structure has different carbons.

Rivals: constitutional isomers made from the right structure by exchanging the ends of two bonds of the same
order, one to three times in a row. Every atom keeps its element, hydrogens and hybridisation, so the rivals are
what a structure generator would also offer: the list of multiplicities cannot tell them apart. Three- and
four-membered rings and bonds between heteroatoms appear only if the right structure has them.

Each tier ranks with the evidence and the parameters that shiftpred ships for it.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import json
import random
import re
import sys
from concurrent.futures import ProcessPoolExecutor
from functools import cache
from pathlib import Path

import numpy as np
import shiftpred
from rdkit import Chem, RDLogger
from shiftpred.chem import canonical_order, carbon_class, murcko_scaffold
from shiftpred.data.nmrshiftdb2_sd import MULT_H, is_calculated, iter_records
from shiftpred.graph import HeavyGraph
from shiftpred.scoring import assign, calibrated_loglik, rank_candidates

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))
from ailsa_desk_chem.c13 import known_solvent  # noqa: E402

RDLogger.DisableLog("rdApp.*")
ELEMENTS = {"C", "N", "O", "S", "P", "F", "Cl", "Br", "I"}
TIERS = ("fast", "accurate")


def in_test_split(smiles: str, inchikey: str) -> bool:
    """shiftpred's scripts/make_splits.py with its default salt."""
    key = murcko_scaffold(Chem.MolFromSmiles(smiles)) or "acyclic:" + inchikey.split("-")[0]
    return int(hashlib.sha256(("shiftpred-v1" + key).encode()).hexdigest()[:12], 16) / 16**12 < 0.1


def suitable(mol: Chem.Mol | None, limits: tuple[int, int]) -> bool:
    if mol is None or not limits[0] <= mol.GetNumAtoms() <= limits[1] or len(Chem.GetMolFrags(mol)) > 1:
        return False
    return all(a.GetSymbol() in ELEMENTS and not a.GetFormalCharge() for a in mol.GetAtoms())


def constitution(mol: Chem.Mol) -> str:
    """Molblock without stereochemistry: the rivals have none either."""
    flat = Chem.Mol(mol)
    Chem.RemoveStereochemistry(flat)
    return Chem.MolToMolBlock(flat)


def solvent(text: str | None) -> str | None:
    """shiftpred's name for an entry such as "Chloroform-D1 (CDCl3)"; None if its models do not know the solvent."""
    for name in re.split(r"[(),]", text or ""):
        if known := known_solvent(name):
            return known
    return None


def nmrexp_cases(path: Path, limits: tuple[int, int]) -> list[dict]:
    import pyarrow.compute as pc
    import pyarrow.parquet as pq

    table = pq.read_table(path, columns=["Filename", "SMILES", "NMR_type", "NMR_processed"])
    table = table.filter(pc.equal(table["NMR_type"], "13C NMR"))
    table = table.filter(pc.match_substring_regex(table["Filename"], r"^10\.1021_acs\.[a-z]+\.4c\d{5}$"))
    found = {}
    for number, row in enumerate(table.to_pylist()):
        mol = Chem.MolFromSmiles(row["SMILES"] or "")
        if not suitable(mol, limits):
            continue
        ranks = list(Chem.CanonicalRankAtoms(mol, breakTies=False, includeChirality=False))
        different = {ranks[a.GetIdx()] for a in carbon_atoms(mol)}
        values = [x[0] for x in ast.literal_eval(row["NMR_processed"])]
        if not all(isinstance(x, (int, float)) for x in values):  # ranges and unreadable numbers
            continue
        lines = sorted({round(float(x), 2) for x in values})
        if len(lines) == len(different) and all(-10 < x < 230 for x in lines):
            case = {"id": f"{row['Filename']}:{number}", "molblock": constitution(mol), "lines": lines}
            found.setdefault(Chem.MolToInchiKey(mol).split("-")[0], case)
    return list(found.values())


def nmrshiftdb2_cases(path: Path, limits: tuple[int, int]) -> list[dict]:
    found = {}
    for record in iter_records(str(path)):
        mol = Chem.MolFromMolBlock(record.molblock)
        if not suitable(mol, limits):
            continue
        inchikey = Chem.MolToInchiKey(mol)
        if not inchikey or inchikey.split("-")[0] in found:
            continue
        smiles, _ = canonical_order(mol)
        if not in_test_split(smiles, inchikey):
            continue
        carbons = {a.GetIdx(): a.GetTotalNumHs() for a in mol.GetAtoms() if a.GetSymbol() == "C"}
        for spectrum in record.spectra:
            if spectrum.nucleus != "13C" or is_calculated(spectrum):
                continue
            shifts = {atom: shift for shift, _, atom in spectrum.signals}
            wrong = [a for _, m, a in spectrum.signals if m and MULT_H[m] != carbons.get(a)]
            if shifts.keys() == carbons.keys() and len(shifts) == len(spectrum.signals) and not wrong:
                found[inchikey.split("-")[0]] = {
                    "id": f"{record.nmrshiftdb_id}:{spectrum.index}",
                    "molblock": constitution(mol),
                    "shifts": shifts,
                    "solvent": solvent(spectrum.meta.get("solvent")),
                }
                break
    return list(found.values())


def small_rings(mol: Chem.Mol) -> int:
    return sum(len(r) < 5 for r in mol.GetRingInfo().AtomRings())


def hetero_bonds(mol: Chem.Mol) -> int:
    return sum(b.GetBeginAtom().GetAtomicNum() != 6 != b.GetEndAtom().GetAtomicNum() for b in mol.GetBonds())


def exchange(mol: Chem.Mol, rnd: random.Random) -> Chem.Mol | None:
    """One exchange a-b, c-d -> a-d, c-b between bonds of the same order; the atoms keep their positions."""
    first, second = rnd.sample(list(mol.GetBonds()), 2)
    if first.GetBondType() != second.GetBondType():
        return None
    a, b = first.GetBeginAtomIdx(), first.GetEndAtomIdx()
    c, d = second.GetBeginAtomIdx(), second.GetEndAtomIdx()
    if rnd.random() < 0.5:
        c, d = d, c
    if len({a, b, c, d}) < 4 or mol.GetBondBetweenAtoms(a, d) or mol.GetBondBetweenAtoms(c, b):
        return None
    rw = Chem.RWMol(mol)
    rw.RemoveBond(a, b)
    rw.RemoveBond(c, d)
    rw.AddBond(a, d, first.GetBondType())
    rw.AddBond(c, b, first.GetBondType())
    return rw.GetMol()


def rivals(truth: Chem.Mol, count: int, rnd: random.Random) -> list[Chem.Mol]:
    kekule = Chem.Mol(truth)
    Chem.Kekulize(kekule, clearAromaticFlags=True)
    for atom in kekule.GetAtoms():
        atom.SetNoImplicit(True)
        atom.SetNumExplicitHs(truth.GetAtomWithIdx(atom.GetIdx()).GetTotalNumHs())
    limits = small_rings(truth), hetero_bonds(truth)
    seen, result = {Chem.MolToSmiles(truth)}, []
    for attempt in range(count * 60):
        candidate = kekule
        for _ in range(1 + attempt % 3):
            candidate = candidate and exchange(candidate, rnd)
        if candidate is None or len(Chem.GetMolFrags(candidate)) > 1:
            continue
        if Chem.SanitizeMol(candidate, catchErrors=True) != Chem.SanitizeFlags.SANITIZE_NONE:
            continue
        if small_rings(candidate) > limits[0] or hetero_bonds(candidate) > limits[1]:
            continue
        smiles = Chem.CanonSmiles(Chem.MolToSmiles(candidate))
        if smiles not in seen:
            seen.add(smiles)
            result.append(candidate)
            if len(result) == count:
                break
    return result


@cache
def model(tier: str):
    if tier == "fast":
        return shiftpred.load_fast()
    import torch

    torch.set_num_threads(1)
    return shiftpred.load_accurate()


def predictions(tier: str, graphs: list[HeavyGraph]) -> list[dict[int, tuple[float, float]]]:
    if tier == "accurate":
        raw = model(tier).predict_many(graphs)
        return [{i: (a["shift"], a["sigma"]) for i, a in p.items()} for p in raw]
    raw = [model(tier).predict(g) for g in graphs]
    return [{i: (a["shift_cppm"] / 100, a["sigma_cppm"] / 100) for i, a in p.items()} for p in raw]


def evaluate(job: tuple[dict, int]) -> dict | None:
    case, count = job
    truth = Chem.MolFromMolBlock(case["molblock"])
    rnd = random.Random(case["id"])
    decoys = rivals(truth, count, rnd)
    if len(decoys) < 10:
        return None
    mols = [truth, *decoys]
    graphs = [HeavyGraph.from_rdkit(m) for m in mols]
    shifts = case.get("shifts")  # by position of the atom; the rivals keep the positions
    if shifts:
        peaks = [(s, truth.GetAtomWithIdx(a).GetTotalNumHs()) for a, s in shifts.items()]
    else:
        peaks = [(s, None) for s in case["lines"]]
    result = {"id": case["id"], "smiles": Chem.MolToSmiles(truth), "candidates": len(mols)}
    for tier in TIERS:
        params = shiftpred.scoring_params(str(Path(shiftpred.MODEL_DIR) / tier / "scoring.json"))
        sigma_of = params["class_sigma"]
        terms, assigned = [], []
        for mol, prediction in zip(mols, predictions(tier, graphs), strict=True):
            carbons = {
                a.GetIdx(): (
                    *prediction[a.GetIdx()],
                    a.GetTotalNumHs(),
                    sigma_of.get(carbon_class(a), sigma_of["_all"]),
                )
                for a in mol.GetAtoms()
                if a.GetSymbol() == "C"
            }
            terms.append(list(carbons.values()))
            if shifts:
                pairs = [(shifts[i], c[0], c[1], c[3]) for i, c in carbons.items()]
                assigned.append(calibrated_loglik(pairs, params["kappa"], params["nu"], norm=params["norm"]))
        posterior, evidence = rank_candidates(peaks, terms, params)
        if shifts:
            pairs = [(shifts[a.GetIdx()], c[0]) for a, c in zip(carbon_atoms(truth), terms[0], strict=True)]
        else:
            pairs = assign(peaks, terms[0])
        errors = [abs(p[0] - p[1]) for p in pairs]
        result[tier] = {
            "rank": place(evidence),
            "posterior": float(posterior[0]),
            "mae": float(np.mean(errors)),
            "max_error": float(np.max(errors)),
            "assigned_rank": place(assigned) if assigned else None,
        }
    return result


def carbon_atoms(mol: Chem.Mol) -> list[Chem.Atom]:
    return [a for a in mol.GetAtoms() if a.GetSymbol() == "C"]


def place(evidence) -> float:
    """Rank of the first candidate; ties share the mean of their ranks."""
    evidence = np.asarray(evidence)
    better = (evidence > evidence[0] + 1e-9).sum()
    equal = (np.abs(evidence - evidence[0]) <= 1e-9).sum()
    return float(better + (equal + 1) / 2)


def summary(results: list[dict]) -> dict:
    rng = np.random.default_rng(0)
    sample = rng.integers(0, len(results), (5000, len(results)))

    def interval(values: np.ndarray) -> list[float]:
        return [round(float(x), 3) for x in np.percentile(values[sample].mean(axis=1), [2.5, 97.5])]

    measures = {
        "top 1": lambda r: r["rank"] <= 1,
        "top 3": lambda r: r["rank"] <= 3,
        "log loss": lambda r: -np.log(max(r["posterior"], 1e-12)),
        "MAE of the right structure": lambda r: r["mae"],
    }
    if results[0]["fast"]["assigned_rank"] is not None:
        measures["top 1, compared atom by atom"] = lambda r: r["assigned_rank"] <= 1
    out = {"cases": len(results), "median candidates": float(np.median([r["candidates"] for r in results]))}
    for name, measure in measures.items():
        values = {t: np.array([measure(r[t]) for r in results], dtype=float) for t in TIERS}
        out[name] = {t: round(float(v.mean()), 3) for t, v in values.items()}
        difference = values["accurate"] - values["fast"]
        out[name]["accurate - fast"] = [round(float(difference.mean()), 3), interval(difference)]
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("spectra", type=Path)
    parser.add_argument("--cases", type=int, default=400)
    parser.add_argument("--rivals", type=int, default=200)
    parser.add_argument("--atoms", type=int, nargs=2, default=(10, 35))
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    read = nmrexp_cases if args.spectra.suffix == ".parquet" else nmrshiftdb2_cases
    everything = read(args.spectra, tuple(args.atoms))
    random.Random(0).shuffle(everything)
    print(f"{len(everything)} unseen measured spectra", flush=True)
    with ProcessPoolExecutor(args.jobs) as pool:
        jobs = [(c, args.rivals) for c in everything[: args.cases]]
        results = [r for r in pool.map(evaluate, jobs, chunksize=4) if r]
    text = json.dumps({"summary": summary(results), "results": results}, indent=1)
    args.output.write_text(text, encoding="utf-8")
    print(json.dumps(summary(results), indent=1))


if __name__ == "__main__":
    main()
