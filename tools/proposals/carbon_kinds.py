"""How often does a carbon at a given 13C shift carry 0, 1, 2 or 3 hydrogens and is sp, sp2 or sp3?

    python carbon_kinds.py structures.smi --jobs 24 --write crates/desk-app/src/propose/carbon_kinds.json

Counts over 60,000 constitutions drawn at random from COCONUT 2.0 (CC0, one SMILES per line), with shifts predicted by shiftpred (mean error 1 to 2 ppm, less
than the width of the bins matters). Structures with 8 to 45 heavy atoms, neutral, of C, H, N, O, S, P and halogens. Three tables: structures
without nitrogen, with nitrogen, and with nitrogen and sulfur, because nitriles, heterocycles and isothiocyanates shift the balance.

Run it with the Python of the chemistry service, without -I.
"""

import argparse
import collections
import json
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from rdkit import Chem, RDLogger

FIRST, STEP, BINS = -10.0, 2.5, 100
KINDS = ("without_nitrogen", "with_nitrogen", "with_nitrogen_and_sulfur")
ELEMENTS = {"C", "H", "N", "O", "S", "P", "F", "Cl", "Br", "I"}


def count(lines):
    from ailsa_desk_chem.c13 import predictor
    from shiftpred.graph import HeavyGraph

    RDLogger.DisableLog("rdApp.*")
    tables = {k: collections.Counter() for k in KINDS}
    n = 0
    mols = []
    for line in lines:
        mol = Chem.MolFromSmiles(line.split()[0]) if line.strip() else None
        if mol is None or not 8 <= mol.GetNumAtoms() <= 45 or "." in line.split()[0]:
            continue
        if any(a.GetSymbol() not in ELEMENTS or a.GetFormalCharge() for a in mol.GetAtoms()):
            continue
        mols.append(mol)
    for mol, shifts in zip(mols, predictor().predict([HeavyGraph.from_rdkit(m) for m in mols], None), strict=True):
        elements = {a.GetSymbol() for a in mol.GetAtoms()}
        kinds = ["with_nitrogen", "with_nitrogen_and_sulfur"][: 1 + ("S" in elements)] if "N" in elements else ["without_nitrogen"]
        kekule = Chem.Mol(mol)
        Chem.Kekulize(kekule, clearAromaticFlags=True)
        n += 1
        for i, value in shifts.items():
            if value[2] != "ok":
                continue
            atom = kekule.GetAtomWithIdx(i)
            pi = sum({Chem.BondType.DOUBLE: 1, Chem.BondType.TRIPLE: 2}.get(b.GetBondType(), 0) for b in atom.GetBonds())
            place = int((value[0] - FIRST) // STEP)
            if 0 <= place < BINS:
                for kind in kinds:
                    tables[kind][place, min(mol.GetAtomWithIdx(i).GetTotalNumHs(), 3), 3 - min(pi, 2)] += 1
    return n, tables


def main():
    p = argparse.ArgumentParser()
    p.add_argument("structures", type=Path)
    p.add_argument("--jobs", type=int, default=8)
    p.add_argument("--write", type=Path)
    a = p.parse_args()
    lines = sorted(set(a.structures.read_text().splitlines()))
    parts = [lines[i :: 4 * a.jobs] for i in range(4 * a.jobs)]
    total, sums = 0, {k: collections.Counter() for k in KINDS}
    with ProcessPoolExecutor(a.jobs) as pool:
        for n, tables in pool.map(count, parts):
            total += n
            for k in sums:
                sums[k].update(tables[k])
    # per bin: hydrogens 0..3, each sp, sp2, sp3
    rows = {k: [[sums[k][b, h, y] for h in range(4) for y in (1, 2, 3)] for b in range(BINS)] for k in sums}
    out = dict(
        about="Carbons per 13C shift: 12 counts per bin, hydrogens 0 to 3 and within each sp, sp2, sp3",
        made_by="tools/proposals/carbon_kinds.py", source="60,000 constitutions drawn at random from COCONUT 2.0, December 2026 (CC0, https://coconut.naturalproducts.net)",
        shifts="predicted by shiftpred 1.2.0", structures=total, first=FIRST, step=STEP, **rows)
    text = json.dumps(out).replace("], [", "],\n [")
    if a.write:
        a.write.write_text(text + "\n")
    print(total, "structures")
    for k in KINDS:
        print(k, sum(sums[k].values()), "carbons; share of 0 to 3 hydrogens, each sp, sp2, sp3, in percent")
        for b, row in enumerate(rows[k]):
            if sum(row):
                print(f"{FIRST + b * STEP:6.1f} {sum(row):7d} " + " ".join(f"{100 * x / sum(row):5.1f}" for x in row))


if __name__ == "__main__":
    main()
