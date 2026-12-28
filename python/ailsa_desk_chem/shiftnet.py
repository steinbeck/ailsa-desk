"""Forward pass of shiftpred's accurate tier in plain NumPy.

Ported from ``shiftpred/model.py`` and ``shiftpred/predict.py`` of shiftpred 1.2.0
(https://github.com/steinbeck/shiftpred, MIT, Christoph Steinbeck). The weights are the unchanged
``models/accurate/model.pt`` of the shiftpred wheel; ``read_weights`` reads that file without PyTorch.
``tests/test_reference.py`` compares the result with the PyTorch original.
"""

from __future__ import annotations

import io
import pickle
import zipfile
from collections import OrderedDict

import numpy as np

_LAYER_NORM_EPS = 1e-5


class _Storage:
    """Stands in for torch.FloatStorage while unpickling."""


class _WeightUnpickler(pickle.Unpickler):
    """Unpickler for a state dict of float32 tensors; refuses every other global."""

    def __init__(self, data: bytes, storages):
        super().__init__(io.BytesIO(data))
        self._storages = storages

    def find_class(self, module: str, name: str):
        allowed = {
            ("torch._utils", "_rebuild_tensor_v2"): self._rebuild_tensor,
            ("torch", "FloatStorage"): _Storage,
            ("collections", "OrderedDict"): OrderedDict,
        }
        try:
            return allowed[(module, name)]
        except KeyError:
            raise pickle.UnpicklingError(f"weight file refers to {module}.{name}") from None

    def persistent_load(self, pid):
        kind, storage_type, key, _device, count = pid
        if kind != "storage" or storage_type is not _Storage:
            raise pickle.UnpicklingError(f"unexpected storage {pid!r} in the weight file")
        array = np.frombuffer(self._storages(key), dtype="<f4")
        if array.size != count:
            raise pickle.UnpicklingError(f"storage {key} has {array.size} values, expected {count}")
        return array

    @staticmethod
    def _rebuild_tensor(storage, offset, size, stride, *_unused):
        count = int(np.prod(size, dtype=np.int64))
        contiguous = tuple(int(np.prod(size[i + 1 :], dtype=np.int64)) for i in range(len(size)))
        if tuple(stride) != contiguous:
            raise pickle.UnpicklingError("weight tensors must be contiguous")
        return storage[offset : offset + count].reshape(size)


def read_weights(data: bytes) -> dict[str, np.ndarray]:
    """State dict of a ``torch.save`` archive as float32 arrays, without PyTorch."""
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        root = next(n for n in archive.namelist() if n.endswith("/data.pkl"))[: -len("data.pkl")]
        if archive.read(root + "byteorder") != b"little":
            raise ValueError("weight file is not little-endian")
        reader = _WeightUnpickler(
            archive.read(root + "data.pkl"), lambda key: archive.read(f"{root}data/{key}")
        )
        return dict(reader.load())


def _silu(x: np.ndarray) -> np.ndarray:
    with np.errstate(over="ignore"):
        return x / (1.0 + np.exp(-x))


class ShiftNet:
    """Message-passing network: atoms and bonds of a batch of structures -> shift and log scale per atom."""

    def __init__(self, weights: dict[str, np.ndarray]):
        w = {k: np.asarray(v, dtype=np.float32) for k, v in weights.items()}

        def linear(name: str) -> tuple[np.ndarray, np.ndarray]:
            return w[name + ".weight"].T.copy(), w[name + ".bias"]

        self._y_mean, self._y_std = float(w["y_mean"]), float(w["y_std"])
        self._inp, self._einp = linear("inp"), linear("einp")
        self._head = linear("head.0"), linear("head.3")
        self._layers = []
        while f"layers.{len(self._layers)}.norm.weight" in w:
            p = f"layers.{len(self._layers)}."
            norm = w[p + "norm.weight"], w[p + "norm.bias"]
            self._layers.append(
                (linear(p + "msg.0"), linear(p + "msg.2"), linear(p + "upd.0"), linear(p + "upd.2"), norm)
            )

    def forward(self, x, edge_index, edge_attr, solvent) -> tuple[np.ndarray, np.ndarray]:
        """Shift (ppm) and Student-t scale (ppm) of every atom.

        ``x``: atom features, ``edge_index``: (source, target) of each directed bond, ``edge_attr``:
        bond features, ``solvent``: one-hot solvent per atom; all as built by ``shiftpred.featurize``.
        """

        def apply(layer, values):
            return values @ layer[0] + layer[1]

        n = x.shape[0]
        # Edges sorted by target atom let us sum the messages per atom with one pass.
        order = np.argsort(edge_index[1], kind="stable")
        src, dst = edge_index[0][order], edge_index[1][order]
        targets, first = np.unique(dst, return_index=True)
        h = apply(self._inp, np.concatenate([x, solvent], axis=1))
        e = apply(self._einp, edge_attr[order])
        for msg0, msg2, upd0, upd2, (gain, bias) in self._layers:
            incoming = np.zeros_like(h)
            if len(dst):
                m = apply(msg2, _silu(apply(msg0, np.concatenate([h[src], h[dst], e], axis=1))))
                incoming[targets] = np.add.reduceat(m, first, axis=0)
            h = h + apply(upd2, _silu(apply(upd0, np.concatenate([h, incoming], axis=1))))
            h = h - h.mean(axis=1, keepdims=True)
            h = h / np.sqrt((h * h).mean(axis=1, keepdims=True) + _LAYER_NORM_EPS) * gain + bias
        out = apply(self._head[1], _silu(apply(self._head[0], h))) if n else np.zeros((0, 2), np.float32)
        return out[:, 0] * self._y_std + self._y_mean, np.exp(np.clip(out[:, 1], -6.0, 4.0))
