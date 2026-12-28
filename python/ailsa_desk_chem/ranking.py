"""Ranking of candidate structures by how well their predicted 13C shifts explain the observed ones.

Follows ``ailsa/ranking/assigned.py`` and ``posterior.py`` (https://github.com/steinbeck/ailsa, MIT,
Christoph Steinbeck) with these differences: candidates are the same structure when their canonical
SMILES agree (ailsa: InChIKey, which merges tautomers although their predictions differ), charges are
kept, and peak lists without atom numbers are accepted.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

from shiftpred.chem import carbon_class
from shiftpred.graph import HeavyGraph

from . import scoring
from .c13 import C13Predictor
from .structures import Structure, inchikey
from .usual import usual


@dataclass
class Observed:
    """One observed 13C line: shift, the atom it was assigned to, and the attached hydrogens, if known."""

    shift: float
    atom: int | None = None
    h: int | None = None


@dataclass
class _Group:
    """All candidates with the same constitution; they differ only in the numbering of their atoms."""

    smiles: str
    structure: Structure
    order: list[int]
    members: list[tuple[int, list[int]]] = field(default_factory=list)  # candidate index, ids in SMILES order


def rank(
    candidates: list[tuple[int, Structure]],
    observed: list[Observed],
    solvent: str | None,
    predictor: C13Predictor,
    details: int,
    progress: Callable[[str, int, int], None],
) -> list[dict]:
    """Ranked list with one entry per distinct structure, best first.

    ``candidates`` pairs each structure with its position in the request. ``details`` is the number of
    top entries that get a table of their atoms.
    """
    groups: dict[str, _Group] = {}
    for done, (index, structure) in enumerate(candidates):
        progress("compare", done, len(candidates))
        smiles, order = structure.smiles_order()
        group = groups.setdefault(smiles, _Group(smiles, structure, order))
        group.members.append((index, order))

    assigned = observed[0].atom is not None
    peaks = [(o.shift, o.h) for o in _with_hydrogens(observed, [s for _, s in candidates])]
    graphs = [HeavyGraph.from_rdkit(g.structure.mol, g.structure.ids) for g in groups.values()]
    predictions = predictor.predict(graphs, solvent, lambda done: progress("predict", done, len(graphs)))
    params = predictor.scoring_params
    entries = []
    for group, prediction in zip(groups.values(), predictions, strict=True):
        carbons = _carbons(group.structure, prediction, predictor)
        terms = [(c["predicted"], c["sigma"], c["h"], c["class_sigma"]) for c in carbons.values()]
        pairs = scoring.pair(peaks, terms) if terms else []
        evidence = scoring.log_evidence(peaks, terms, pairs, params)
        if assigned:
            tables = [
                (index, _assigned_table(observed, carbons, dict(zip(order, group.order, strict=True))))
                for index, order in group.members
            ]
        else:
            numbers = list(carbons)
            tables = [(group.members[0][0], [(numbers[j], observed[i].shift, numbers[j]) for i, j in pairs])]
        # The numbering that fits best stands for the structure.
        index, table = min(tables, key=lambda t: (_mae(t[1], carbons), t[0]))
        entries.append((evidence, _mae(table, carbons), index, table, carbons, group))

    probabilities = scoring.posterior([e[0] for e in entries], params) if entries else []
    order = sorted(range(len(entries)), key=lambda i: (-entries[i][0], entries[i][1], entries[i][2]))
    result = []
    for position, i in enumerate(order, start=1):
        evidence, mae, index, table, carbons, group = entries[i]
        atoms = [_atom_row(number, shift, carbons[source]) for number, shift, source in sorted(table)]
        worst = max(atoms, key=lambda a: abs(a["error"]), default=None)
        result.append(
            {
                "rank": position,
                "candidate": index,
                "same_structure": [m for m, _ in group.members if m != index],
                "smiles": group.smiles,
                "inchikey": inchikey(group.structure),
                "log_evidence": round(evidence, 4) if atoms else None,
                "posterior": probabilities[i],
                "mae": round(mae, 3) if atoms else None,
                "max_error": abs(worst["error"]) if worst else None,
                "worst_atom": worst["atom"] if worst else None,
                "compared": len(atoms),
                "outside_usual95": sum(
                    a["usual95"] is not None and abs(a["error"]) > a["usual95"] for a in atoms
                ),
                "atoms": atoms if position <= details else None,
            }
        )
    return result


def _with_hydrogens(observed: list[Observed], structures: list[Structure]) -> list[Observed]:
    """Fill in missing hydrogen counts of assigned peaks on which all candidates agree."""
    counts: dict[int, set[int]] = {}
    for structure in structures:
        for atom, number in zip(structure.mol.GetAtoms(), structure.ids, strict=True):
            counts.setdefault(number, set()).add(atom.GetTotalNumHs())
    return [
        Observed(o.shift, o.atom, next(iter(counts[o.atom])))
        if o.h is None and o.atom is not None and len(counts.get(o.atom, ())) == 1
        else o
        for o in observed
    ]


def _carbons(structure: Structure, prediction: dict, predictor: C13Predictor) -> dict[int, dict]:
    carbons = {}
    for atom, number in zip(structure.mol.GetAtoms(), structure.ids, strict=True):
        if number not in prediction:
            continue
        shift, sigma, status, support = prediction[number]
        kind = carbon_class(atom)
        carbons[number] = {
            "predicted": shift,
            "sigma": sigma,
            "interval": predictor.interval(kind, support, shift, sigma),
            "status": status,
            "usual95": usual().atom(atom, status),
            "h": atom.GetTotalNumHs(),
            "class_sigma": predictor.class_sigma(kind),
        }
    return carbons


def _assigned_table(
    observed: list[Observed], carbons: dict[int, dict], source: dict[int, int]
) -> list[tuple]:
    """(atom, observed shift, atom of the predicted structure that takes its place)."""
    return [(o.atom, o.shift, source[o.atom]) for o in observed if source.get(o.atom) in carbons]


def _mae(table: list[tuple], carbons: dict[int, dict]) -> float:
    if not table:
        return float("inf")
    return sum(abs(carbons[source]["predicted"] - shift) for _, shift, source in table) / len(table)


def _atom_row(number: int, shift: float, carbon: dict) -> dict:
    return {
        "atom": number,
        "observed": shift,
        "predicted": round(carbon["predicted"], 2),
        "error": round(carbon["predicted"] - shift, 2),
        "sigma": round(carbon["sigma"], 3),
        "interval90": [round(x, 2) for x in carbon["interval"]],
        "usual95": carbon["usual95"],
        "status": carbon["status"],
    }
