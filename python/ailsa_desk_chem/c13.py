"""13C shift prediction with shiftpred's models, read into NumPy arrays."""

from __future__ import annotations

import hashlib
import json
import os
import threading
from collections.abc import Callable, Iterator

import numpy as np
from shiftpred import MODEL_DIR
from shiftpred import __version__ as shiftpred_version
from shiftpred.fast import perceive, wl_keys
from shiftpred.featurize import featurize_mol, solvent_onehot
from shiftpred.graph import HeavyGraph
from shiftpred.support import mondrian_key
from shiftpred.uncertainty import interval

from .errors import UNAVAILABLE, RpcError
from .scoring import check_params
from .shiftnet import ShiftNet, read_weights

# sha256 of the files of shiftpred 1.2.0. Another file could change predictions and rankings silently.
MODEL_SHA256 = {
    "model.pt": "421b0cd8bfc7bf66f63dc845c5f91f0e52449d23dc100c27a47ee91110ec59d7",
    "support.spft": "2e112a721eed0ddf6afb967246acbb23c9d1c03eed54108c26bf429b9c7a6339",
    "conformal.json": "09ea02019efb5ef17a1b8b0623a751ef542ba35131789b40f7cc9afe32036445",
    "scoring.json": "86eb41934a60825d6c766c71105a29332bfd550fbff367058fdc5dff5c77dc3f",
}

# shiftpred matches solvent names exactly and treats every other spelling as "other".
SOLVENTS = ("CDCl3", "CD3OD", "DMSO", "C6D6", "Acetone", "CD3CN", "CD2Cl2", "Pyr", "D2O")
_SOLVENT_ALIASES = {
    **{name.lower(): name for name in SOLVENTS},
    "chloroform-d": "CDCl3",
    "chloroform": "CDCl3",
    "meod": "CD3OD",
    "methanol-d4": "CD3OD",
    "methanol": "CD3OD",
    "dmso-d6": "DMSO",
    "benzene-d6": "C6D6",
    "benzene": "C6D6",
    "acetone-d6": "Acetone",
    "acetonitrile-d3": "CD3CN",
    "acetonitrile": "CD3CN",
    "dichloromethane-d2": "CD2Cl2",
    "dichloromethane": "CD2Cl2",
    "pyridine-d5": "Pyr",
    "pyridine": "Pyr",
    "c5d5n": "Pyr",
    "water": "D2O",
    "h2o+d2o": "D2O",
    "d2o+h2o": "D2O",
}

INTERVAL_LEVEL = 0.9
# Structures per forward pass; larger batches are slower because they leave the processor cache.
BATCH = 32


def known_solvent(name: str) -> str | None:
    """shiftpred's name of a solvent, or None if its models do not know the solvent."""
    return _SOLVENT_ALIASES.get(name.strip().lower())


class SupportTable:
    """How well the training data cover the environment of an atom.

    Same answer as ``shiftpred.support.Support``, but the 0.8 million records stay in arrays
    instead of a dictionary: loading takes milliseconds instead of a second and 300 MB less memory.
    """

    _MAGIC = b"SPFT1\0"  # key definition 1: no ring size in the atom invariant
    _KEY_VERSION = 1
    _MIN_COUNT = 2
    _RECORD = np.dtype(
        [("radius", "u1"), ("key", "<u8"), ("shift", "<i4"), ("sigma", "<u4"), ("count", "<u4")]
    )

    def __init__(self, data: bytes):
        if data[:6] != self._MAGIC:
            raise ValueError("unknown format of the support table")
        self._rmax, count = (int(x) for x in np.frombuffer(data, "<u4", 2, offset=6))
        records = np.frombuffer(data, self._RECORD, count, offset=14)
        records = records[records["count"] >= self._MIN_COUNT]
        # The file is sorted by radius and key, so each radius is one sorted block.
        self._keys = [records["key"][records["radius"] == r].copy() for r in range(self._rmax + 1)]

    def radii(self, graph: HeavyGraph) -> list[int]:
        """Per atom the largest radius (in bonds) up to which its environment occurs in the training data."""
        invariants, neighbours, _status, _is_carbon = perceive(graph, self._KEY_VERSION)
        best = np.full(graph.n, -1)
        alive = np.ones(graph.n, dtype=bool)
        for r, keys in enumerate(wl_keys(invariants, neighbours, self._rmax)):
            table = self._keys[r]
            if not len(table):
                break
            wanted = np.array(keys, dtype=np.uint64)
            position = np.minimum(np.searchsorted(table, wanted), len(table) - 1)
            alive &= table[position] == wanted
            best[alive] = r
        return best.tolist()


class C13Predictor:
    """shiftpred's accurate tier: shift, sigma, 90 % interval and support for every carbon."""

    def __init__(self, directory: str | None = None):
        directory = directory or os.path.join(MODEL_DIR, "accurate")
        content = {}
        for name, expected in MODEL_SHA256.items():
            path = os.path.join(directory, name)
            try:
                with open(path, "rb") as fh:
                    content[name] = fh.read()
            except OSError as exc:
                raise RpcError(UNAVAILABLE, f"model file {name} cannot be read: {exc.strerror}") from exc
            if hashlib.sha256(content[name]).hexdigest() != expected:
                raise RpcError(UNAVAILABLE, f"model file {name} is damaged (wrong checksum)")
        self._net = ShiftNet(read_weights(content["model.pt"]))
        self._support = SupportTable(content["support.spft"])
        self._conformal = json.loads(content["conformal.json"])
        self.scoring_params = check_params(json.loads(content["scoring.json"]))
        self.info = {
            "name": "shiftpred",
            "version": shiftpred_version,
            "tier": "accurate",
            "sha256": MODEL_SHA256["model.pt"],
        }

    def class_sigma(self, carbon_class: str) -> float:
        table = self.scoring_params["class_sigma"]
        return table.get(carbon_class, table["_all"])

    def interval(self, carbon_class: str, support: int, shift: float, sigma: float) -> tuple[float, float]:
        """Interval that held the measured shift in about 90 % of the cases in shiftpred's evaluation."""
        return interval(self._conformal, mondrian_key(carbon_class, support), shift, sigma, INTERVAL_LEVEL)

    def predict(
        self, graphs: list[HeavyGraph], solvent: str | None, step: Callable[[int], None] = lambda done: None
    ) -> Iterator[dict]:
        """Per structure ``{atom id: (shift, sigma, status, support)}`` for its carbons.

        ``step`` is called with the number of finished structures after each batch.
        """
        solvent_row = solvent_onehot(solvent)
        for start in range(0, len(graphs), BATCH):
            step(start)
            chunk = graphs[start : start + BATCH]
            features, problems = zip(*(self._featurize(g) for g in chunk), strict=True)
            offsets = np.cumsum([0] + [g.n for g in chunk])
            shift, sigma = self._net.forward(
                np.concatenate([f["x"] for f in features]),
                np.concatenate(
                    [f["edge_index"] + o for f, o in zip(features, offsets, strict=False)], axis=1
                ),
                np.concatenate([f["edge_attr"] for f in features]),
                np.broadcast_to(solvent_row, (offsets[-1], len(solvent_row))),
            )
            for g, problem, o in zip(chunk, problems, offsets, strict=False):
                support = self._support.radii(g)
                yield {
                    g.ids[i]: (
                        float(shift[o + i]),
                        float(sigma[o + i]),
                        problem or _status(support[i]),
                        support[i],
                    )
                    for i in range(g.n)
                    if g.elements[i] == "C"
                }

    @staticmethod
    def _featurize(graph: HeavyGraph) -> tuple[dict, str | None]:
        # The detour through HeavyGraph.to_rdkit is the path shiftpred was trained with; it drops E/Z.
        mol, status = graph.to_rdkit()
        return featurize_mol(mol), None if status == "ok" else "valence_violation"


def _status(support: int) -> str:
    return "ok" if support >= 3 else "low_support" if support >= 0 else "unknown_environment"


_lock = threading.Lock()
_predictor: C13Predictor | None = None


def predictor() -> C13Predictor:
    """The process-wide predictor, loaded on first use."""
    global _predictor
    with _lock:
        if _predictor is None:
            _predictor = C13Predictor()
        return _predictor
