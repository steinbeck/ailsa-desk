"""Write python/tests/data/reference.json: predictions of the original shiftpred 1.2.0 with PyTorch.

    uv run --project python --group reference python tools/chem-evaluation/reference.py

The test suite compares the NumPy port with this file on every platform.
"""

from __future__ import annotations

import json
from pathlib import Path

import shiftpred
from shiftpred.graph import HeavyGraph

OUTPUT = Path(__file__).resolve().parents[2] / "python" / "tests" / "data" / "reference.json"
SOLVENTS = [None, "CDCl3", "CD3OD", "DMSO", "Pyr"]
# Common compounds, chosen for variety: ring sizes, heteroatoms, charges, stereocentres, multiple bonds.
SMILES = """
C CC C=C C#C CO C=O C#N CN CC(=O)O C1CC1 C1CCC1 C1CCCC1 C1CCCCC1 C1CCCCCCC1 C1CO1 C1CN1 c1ccccc1 c1ccncc1 c1ccoc1
c1ccsc1 c1cc[nH]c1 c1cnc[nH]1 c1ccc2ccccc2c1 c1ccc2[nH]ccc2c1 c1ccc2ncccc2c1 CS(C)=O CS(=O)(=O)C CP(C)(C)=O C[Si](C)(C)C
CC(F)(F)F ClC(Cl)Cl BrCCBr ICC CB(O)O C[Se]C C[N+](C)(C)C [O-][N+](=O)c1ccccc1 CC(=O)[O-] c1cc[nH+]cc1 CN=C=S CC=C=C N#CC=C
CC(C)Cc1ccc(cc1)[C@@H](C)C(=O)O
CC(=O)Oc1ccccc1C(=O)O
CN1C=NC2=C1C(=O)N(C(=O)N2C)C
CC(=O)Nc1ccc(O)cc1
COc1cc(C=O)ccc1O
C=CCc1ccc(O)c(OC)c1
CC1=CC[C@@H](CC1)C(C)=C
CC1(C)[C@@H]2CC[C@@]1(C)C(=O)C2
CC1=CC[C@H]2C[C@@H]1C2(C)C
CC(C)[C@@H]1CC[C@@H](C)C[C@H]1O
OC[C@H]1O[C@@H](O)[C@H](O)[C@@H](O)[C@@H]1O
C[C@H](N)C(=O)O
N[C@@H](Cc1c[nH]c2ccccc12)C(=O)O
O=c1cc(-c2ccccc2)oc2ccccc12
O=c1c(O)c(-c2ccc(O)c(O)c2)oc2cc(O)cc(O)c12
O=c1ccc2ccccc2o1
CN1CCC[C@H]1c1cccnc1
CN1[C@H]2CC[C@@H]1[C@H]([C@H](C2)OC(=O)c1ccccc1)C(=O)OC
COc1ccc2nccc([C@@H](O)[C@@H]3C[C@@H]4CCN3C[C@@H]4C=C)c2c1
CN1CC[C@]23c4c5ccc(O)c4O[C@H]2[C@@H](O)C=C[C@H]3[C@H]1C5
C[C@]12CC[C@H]3[C@@H](CCC4=CC(=O)CC[C@]34C)[C@@H]1CC[C@@H]2O
C[C@H](CCCC(C)C)[C@H]1CC[C@H]2[C@@H]3CC=C4C[C@@H](O)CC[C@]4(C)[C@H]3CC[C@]12C
CC1=C(C(=O)C[C@@H]1OC(=O)C1C(C1(C)C)C=C(C)C)CC=C
C[C@@H]1CC[C@H]2[C@@H](C)C(=O)O[C@@H]3O[C@@]4(C)CC[C@@H]1[C@@]23OO4
CC1(C)S[C@@H]2[C@H](NC(=O)Cc3ccccc3)C(=O)N2[C@H]1C(=O)O
COc1cccc2C(=O)c3c(O)c4C[C@](O)(C[C@H](O[C@H]5C[C@H](N)[C@H](O)[C@H](C)O5)c4c(O)c3C(=O)c12)C(=O)CO
CC(C)=CCC/C(C)=C/CO
CC(C)=CCC/C(C)=C\\CO
C/C=C/C(=O)O
OCC(O)CO
O=C1CCCCCN1
CCOP(=O)(OCC)OCC
Clc1ccc(cc1)C(c1ccc(Cl)cc1)C(Cl)(Cl)Cl
O=C(O)CC(O)(CC(=O)O)C(=O)O
Nc1ncnc2n(cnc12)[C@@H]1O[C@H](CO)[C@@H](O)[C@H]1O
CC(=O)C1=C(O)C(C)=C(O)C2(C)C1Oc1c2c(O)c(C)c(O)c1C(C)=O
""".split()


def main() -> None:
    model = shiftpred.load_accurate()
    items = []
    for i, smiles in enumerate(SMILES):
        solvent = SOLVENTS[i % len(SOLVENTS)]
        prediction = model.predict(HeavyGraph.from_smiles(smiles), solvent=solvent)
        words = {"ok": "ok", "low support": "low_support", "unknown environment": "unknown_environment"}
        items.append(
            {
                "smiles": smiles,
                "solvent": solvent,
                "atom": [i + 1 for i in prediction],
                "shift": [round(a["shift"], 5) for a in prediction.values()],
                "sigma": [round(a["sigma"], 6) for a in prediction.values()],
                "status": [words[a["status"]] for a in prediction.values()],
            }
        )
    lines = ",\n".join(json.dumps(x) for x in items)
    OUTPUT.write_text(f"[\n{lines}\n]\n", encoding="utf-8", newline="\n")
    print(f"{len(items)} structures -> {OUTPUT}")


if __name__ == "__main__":
    main()
