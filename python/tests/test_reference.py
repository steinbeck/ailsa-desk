"""The ported numerics against their originals. Needs SciPy, and PyTorch for the network."""

from __future__ import annotations

import json
import random

import numpy as np
import pytest
from conftest import DATA
from shiftpred.graph import HeavyGraph

from ailsa_desk_chem import scoring
from ailsa_desk_chem.c13 import predictor

SMILES = [x["smiles"] for x in json.loads((DATA / "reference.json").read_text())]


def test_assignment_equals_scipy_including_ties():
    from scipy.optimize import linear_sum_assignment

    rng = np.random.default_rng(1)
    for trial in range(600):
        shape = rng.integers(1, 14, 2)
        # Few distinct values make many assignments equally good.
        cost = rng.integers(0, 4, shape).astype(float) if trial % 2 else rng.random(shape)
        if trial % 3 == 0:
            cost = (
                np.abs(rng.integers(0, 20, shape[0])[:, None] - rng.integers(0, 20, shape[1])[None, :]) * 1.0
            )
        rows, cols = linear_sum_assignment(cost)
        assert scoring.linear_sum_assignment(cost) == (rows.tolist(), cols.tolist())


@pytest.mark.parametrize("norm", ["sum", "sqrt"])
def test_evidence_and_posterior_equal_shiftpred(norm):
    from shiftpred.scoring import rank_candidates

    params = {**predictor().scoring_params, "norm": norm}
    rnd = random.Random(2)
    for trial in range(300):
        n = rnd.randint(1, 25)
        hydrogens = [rnd.randint(0, 3) for _ in range(n)]
        peaks = [(rnd.uniform(0, 200), h if trial % 3 else None) for h in hydrogens]
        candidates = []
        for _ in range(4):
            # With and without the same hydrogen counts, with and without the same number of carbons.
            m = n if trial % 2 else max(1, n + rnd.randint(-3, 3))
            hs = rnd.sample(hydrogens, n) if m == n else [rnd.randint(0, 3) for _ in range(m)]
            candidates.append(
                [(rnd.uniform(0, 200), rnd.uniform(0.1, 5), h, rnd.uniform(0.4, 2)) for h in hs]
            )
        posterior, evidence = rank_candidates(peaks, candidates, params)
        ours = [scoring.log_evidence(peaks, c, scoring.pair(peaks, c), params) for c in candidates]
        assert ours == pytest.approx(evidence.tolist(), rel=1e-12)
        assert scoring.posterior(ours, params) == pytest.approx(posterior.tolist(), rel=1e-9, abs=1e-300)


def test_network_equals_pytorch():
    pytest.importorskip("torch")
    import shiftpred

    graphs = [HeavyGraph.from_smiles(s) for s in SMILES]
    original = shiftpred.load_accurate().predict_many(graphs, ["CDCl3"] * len(graphs))
    ours = list(predictor().predict(graphs, "CDCl3"))
    worst = 0.0
    for a, b in zip(original, ours, strict=True):
        assert a.keys() == b.keys()
        for atom, x in a.items():
            shift, sigma, status, support = b[atom]
            assert (status.replace("_", " "), support) == (x["status"], x["support"])
            worst = max(worst, abs(shift - x["shift"]), abs(sigma - x["sigma"]))
    assert worst < 5e-4
