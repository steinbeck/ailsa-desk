"""The methods of the service: checks of the parameters and assembly of the results.

Importing this module imports RDKit and NumPy, which takes a while; the server does it in the
background. PROTOCOL.md describes parameters and results for clients.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Protocol

from shiftpred.chem import carbon_class
from shiftpred.graph import HeavyGraph

from . import c13, lsd, ranking, structures
from .errors import INVALID_STRUCTURE, RpcError, invalid_params
from .usual import usual


class Call(Protocol):
    def progress(self, stage: str, done: int, total: int | None) -> None:
        """Report progress; raises if the client has cancelled the call."""


def mol_from_molblock(params: dict, call: Call) -> dict:
    return structures.describe(structures.from_molblock(_text(params, "molblock")))


def mol_from_smiles(params: dict, call: Call) -> dict:
    return structures.describe(structures.from_smiles(_text(params, "smiles")))


def mol_layout(params: dict, call: Call) -> dict:
    return structures.describe(structures.read(params.get("mol")), new_layout=True)


def mol_to_sdf(params: dict, call: Call) -> dict:
    items = []
    records = _list(params, "records")
    for i, record in enumerate(records):
        call.progress("write", i, len(records))
        where = f"records[{i}]"
        if not isinstance(record, dict):
            raise invalid_params("a record must be an object", where)
        fields = record.get("fields", {})
        if not isinstance(fields, dict) or not all(isinstance(v, str) for v in fields.values()):
            raise invalid_params("fields must map names to strings", where)
        name = record.get("name", "")
        if not isinstance(name, str):
            raise invalid_params("name must be a string", where)
        items.append((structures.read(record.get("mol"), f"{where}.mol"), name, fields))
    return {"sdf": structures.to_sdf(items)}


def mol_substructure(params: dict, call: Call) -> dict:
    query = structures.compile_smarts(_text(params, "smarts"))
    limit = _count(params, "max_matches", 100)
    mols = _list(params, "mols")
    results = []
    for i, mol in enumerate(mols):
        call.progress("search", i, len(mols))
        results.append(structures.matches(structures.read(mol, f"mols[{i}]"), query, limit))
    return {"matches": results}


def lsd_parse_solutions(params: dict, call: Call) -> dict:
    text = _text(params, "text")
    found, complete = [], False
    for item in lsd.solutions(text):
        call.progress("parse", len(found), None)
        if "complete" in item:
            complete = item["complete"]
            break
        smiles, problem = None, None
        mol = {"atoms": item["atoms"], "bonds": item["bonds"]}
        try:
            smiles = structures.from_graph(mol).smiles
        except RpcError as exc:
            problem = exc.message
        found.append({"number": item["number"], "mol": mol, "smiles": smiles, "problem": problem})
    return {"solutions": found, "complete": complete}


def predict_c13(params: dict, call: Call) -> dict:
    solvent = _solvent(params)
    mols = [structures.read(mol, f"mols[{i}]") for i, mol in enumerate(_list(params, "mols"))]
    predictor = c13.predictor()
    graphs = [HeavyGraph.from_rdkit(s.mol, s.ids) for s in mols]
    results = []
    predictions = predictor.predict(graphs, solvent, lambda done: call.progress("predict", done, len(mols)))
    for structure, prediction in zip(mols, predictions, strict=True):
        atoms = []
        for atom, number in zip(structure.mol.GetAtoms(), structure.ids, strict=True):
            if number not in prediction:
                continue
            shift, sigma, status, support = prediction[number]
            low, high = predictor.interval(carbon_class(atom), support, shift, sigma)
            atoms.append(
                {
                    "atom": number,
                    "shift": round(shift, 2),
                    "sigma": round(sigma, 3),
                    "interval90": [round(low, 2), round(high, 2)],
                    "usual95": usual().atom(atom, status),
                    "status": status,
                }
            )
        results.append(atoms)
    return {"predictions": results, "solvent": solvent, "model": predictor.info}


def rank_candidates(params: dict, call: Call) -> dict:
    solvent = _solvent(params)
    observed = _observed(params)
    given = _list(params, "candidates")
    if not given:
        raise invalid_params("candidates must not be empty", "candidates")
    candidates, rejected = [], []
    for i, mol in enumerate(given):
        call.progress("read", i, len(given))
        try:
            candidates.append((i, structures.read(mol, f"candidates[{i}]")))
        except RpcError as exc:
            # One impossible structure must not hide the ranking of the others.
            if exc.code != INVALID_STRUCTURE:
                raise
            rejected.append({"candidate": i, "problem": exc.message})
    predictor = c13.predictor()
    ranked = ranking.rank(
        candidates, observed, solvent, predictor, _count(params, "details", 100), call.progress
    )
    usual_mae95, usual_outside95 = usual().structure(len(observed))
    return {
        "ranking": ranked,
        "rejected": rejected,
        "usual_mae95": usual_mae95,
        "usual_outside95": usual_outside95,
        "solvent": solvent,
        "model": predictor.info,
    }


METHODS: dict[str, Callable[[dict, Call], dict]] = {
    "mol.from_molblock": mol_from_molblock,
    "mol.from_smiles": mol_from_smiles,
    "mol.layout": mol_layout,
    "mol.to_sdf": mol_to_sdf,
    "mol.substructure": mol_substructure,
    "lsd.parse_solutions": lsd_parse_solutions,
    "predict.c13": predict_c13,
    "rank.candidates": rank_candidates,
}


def warm_up() -> None:
    """Load the models and run every library once, so that the first real call is fast."""
    params = {"candidates": [{"smiles": "CCO"}], "observed": [{"shift": 18.0}, {"shift": 58.0}]}
    rank_candidates(params, _Silent())
    mol_from_smiles({"smiles": "c1ccccc1O"}, _Silent())


class _Silent:
    def progress(self, stage: str, done: int, total: int | None) -> None:
        pass


# ---------------------------------------------------------------------------------- parameters


def _text(params: dict, key: str) -> str:
    value = params.get(key)
    if not isinstance(value, str):
        raise invalid_params(f"{key} must be a string", key)
    return value


def _list(params: dict, key: str) -> list:
    value = params.get(key)
    if not isinstance(value, list):
        raise invalid_params(f"{key} must be an array", key)
    return value


def _count(params: dict, key: str, default: int) -> int:
    value = params.get(key, default)
    if type(value) is not int or value < 0:
        raise invalid_params(f"{key} must be a non-negative integer", key)
    return value


def _solvent(params: dict) -> str | None:
    value = params.get("solvent")
    if value is None:
        return None
    name = c13.known_solvent(value) if isinstance(value, str) else None
    if name is None:
        known = ", ".join(c13.SOLVENTS)
        raise invalid_params(f"unknown solvent; use null or one of {known}", "solvent")
    return name


def _observed(params: dict) -> list[ranking.Observed]:
    peaks = []
    for i, item in enumerate(_list(params, "observed")):
        where = f"observed[{i}]"
        if not isinstance(item, dict):
            raise invalid_params("an observed shift must be an object", where)
        shift, atom, h = item.get("shift"), item.get("atom"), item.get("h")
        if type(shift) not in (int, float) or not math.isfinite(shift):
            raise invalid_params("shift must be a number", where)
        if atom is not None and type(atom) is not int:
            raise invalid_params("atom must be an integer or null", where)
        if h is not None and (type(h) is not int or not 0 <= h <= 4):
            raise invalid_params("h must be null or an integer from 0 to 4", where)
        peaks.append(ranking.Observed(float(shift), atom, h))
    if not peaks:
        raise invalid_params("observed must not be empty", "observed")
    atoms = [p.atom for p in peaks if p.atom is not None]
    if atoms and (len(atoms) != len(peaks) or len(set(atoms)) != len(atoms)):
        raise invalid_params("give either every observed shift its own atom or none of them", "observed")
    return peaks
