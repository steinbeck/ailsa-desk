"""Compare the NumPy port of shiftpred's accurate tier with the PyTorch original on many structures.

    uv run --project python --group reference python tools/chem-evaluation/parity.py structures.smi --count 5000

The file holds one SMILES per line (further columns are ignored) or is an SD file.
"""

from __future__ import annotations

import argparse
import platform
import random
import sys
import time
from pathlib import Path

import numpy as np
from rdkit import Chem, RDLogger
from shiftpred.graph import HeavyGraph

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))
from ailsa_desk_chem.c13 import BATCH, SOLVENTS, predictor  # noqa: E402

RDLogger.DisableLog("rdApp.*")


def structures(path: Path) -> set[str]:
    if path.suffix in (".sd", ".sdf"):
        mols = Chem.SDMolSupplier(str(path))
        found = {Chem.MolToSmiles(m) for m in mols if m is not None and m.GetNumAtoms()}
    else:
        found = {line.split()[0] for line in path.read_text(encoding="utf-8").splitlines() if line.strip()}
    return {s for s in found if Chem.MolFromSmiles(s) is not None}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("structures", type=Path)
    parser.add_argument("--count", type=int, default=5000)
    args = parser.parse_args()
    import shiftpred
    import torch

    torch.set_num_threads(1)
    everything = sorted(structures(args.structures))
    chosen = random.Random(0).sample(everything, min(args.count, len(everything)))
    graphs = [HeavyGraph.from_smiles(s) for s in chosen]
    original, ours = shiftpred.load_accurate(), predictor()
    shift_errors, sigma_errors, different = [], [], 0
    seconds = {"PyTorch": 0.0, "NumPy": 0.0}
    names = (None, *SOLVENTS)
    for k, solvent in enumerate(names):
        part = graphs[k :: len(names)]
        start = time.perf_counter()
        a = original.predict_many(part, [solvent] * len(part), batch=BATCH)
        middle = time.perf_counter()
        b = list(ours.predict(part, solvent))
        seconds["PyTorch"] += middle - start
        seconds["NumPy"] += time.perf_counter() - middle
        for x, y in zip(a, b, strict=True):
            assert x.keys() == y.keys()
            for atom, value in x.items():
                shift, sigma, status, support = y[atom]
                shift_errors.append(abs(shift - value["shift"]))
                sigma_errors.append(abs(sigma - value["sigma"]))
                expected = value["status"].split(":")[0].replace(" ", "_")
                different += (status, support) != (expected, value["support"])
    atoms = [g.n for g in graphs]
    print(f"{platform.system()} {platform.machine()}: {len(graphs)} structures, {len(shift_errors)} carbons,")
    print(f"  heavy atoms: median {np.median(atoms):.0f}, largest {max(atoms)}")
    print(f"  largest deviation: shift {max(shift_errors):.2e} ppm, sigma {max(sigma_errors):.2e} ppm")
    print(f"  different status or support: {different}")
    for name, value in seconds.items():
        print(f"  {name}: {value / len(graphs) * 1e3:.2f} ms per structure in batches of {BATCH}")


if __name__ == "__main__":
    main()
