"""How far predictions usually are from measurements when the structure is right.

``usual.json`` holds quantiles of the deviation, measured on structures that the model has not seen in
training; tools/chem-evaluation/usual.py wrote it and documents the method. It answers two questions
about a candidate: which carbons deviate more than 95 % of the carbons of right structures, and is the
mean deviation larger than that of 95 % of the right structures.
"""

from __future__ import annotations

import json
from functools import cache
from pathlib import Path

from rdkit import Chem

FILE = Path(__file__).with_name("usual.json")


def hybridisation(atom: Chem.Atom) -> str:
    """The two groups of the table; sp carbons are too rare for a group of their own."""
    return "sp3" if atom.GetHybridization() == Chem.HybridizationType.SP3 else "sp2 or sp"


class Usual:
    def __init__(self, table: dict):
        self.model = table["model"]
        self._atoms = {(x["hybridisation"], x["status"]): x["deviation"]["95"] for x in table["atoms"]}
        self._sizes = table["structures"]

    def atom(self, atom: Chem.Atom, status: str) -> float | None:
        """Deviation in ppm that 95 % of such carbons stay below; None where there are no data."""
        return self._atoms.get((hybridisation(atom), status))

    def structure(self, carbons: int) -> tuple[float, int]:
        """For a structure with so many compared carbons: the mean deviation in ppm, and the number of
        carbons outside their own usual range, that 95 % of the right structures do not exceed."""
        size = next(x for x in reversed(self._sizes) if carbons >= x["carbons_from"])
        return size["mae"]["95"], int(size["share_outside"]["95"] * carbons + 1e-9)


@cache
def usual() -> Usual:
    return Usual(json.loads(FILE.read_text(encoding="utf-8")))
