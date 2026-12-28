"""Evidence of a candidate structure for an observed 13C peak list, without SciPy.

Ported from ``shiftpred/scoring.py`` of shiftpred 1.2.0 (https://github.com/steinbeck/shiftpred, MIT,
Christoph Steinbeck), which needs SciPy. ``linear_sum_assignment`` is ported from SciPy's
``rectangular_lsap.cpp`` (BSD-3-Clause, PM Larsen) including its order of ties, because equally good
assignments can carry different evidence. ``tests/test_reference.py`` compares both with the originals.
"""

from __future__ import annotations

import math

import numpy as np

# Evidence of a candidate without any comparable carbon, as in shiftpred.
NO_EVIDENCE = -1e9

# (shift, number of attached hydrogens or None when it is unknown)
Peak = tuple[float, int | None]
# (predicted shift, sigma of the model, number of attached hydrogens, sigma of the carbon class)
Carbon = tuple[float, float, int, float]


def linear_sum_assignment(cost: np.ndarray) -> tuple[list[int], list[int]]:
    """Minimum-cost assignment of rows to columns; same result as SciPy's function of that name."""
    transposed = cost.shape[1] < cost.shape[0]
    c = (cost.T if transposed else cost).tolist()
    nr, nc = len(c), len(c[0]) if c else 0
    u, v = [0.0] * nr, [0.0] * nc
    path, col4row, row4col = [-1] * nc, [-1] * nr, [-1] * nc
    for current in range(nr):
        remaining = list(range(nc - 1, -1, -1))
        shortest = [math.inf] * nc
        seen_rows, seen_cols = [], []
        i, sink, low = current, -1, 0.0
        while sink == -1:
            seen_rows.append(i)
            index, lowest = -1, math.inf
            row, ui = c[i], u[i]
            for it, j in enumerate(remaining):
                r = low + row[j] - ui - v[j]
                if r < shortest[j]:
                    path[j] = i
                    shortest[j] = r
                s = shortest[j]
                if s < lowest or (s == lowest and row4col[j] == -1):
                    lowest, index = s, it
            low = lowest
            j = remaining[index]
            if row4col[j] == -1:
                sink = j
            else:
                i = row4col[j]
            seen_cols.append(j)
            remaining[index] = remaining[-1]
            remaining.pop()
        u[current] += low
        for i in seen_rows:
            if i != current:
                u[i] += low - shortest[col4row[i]]
        for j in seen_cols:
            v[j] -= low - shortest[j]
        j = sink
        while True:
            i = path[j]
            row4col[j] = i
            col4row[i], j = j, col4row[i]
            if i == current:
                break
    if transposed:
        rows = sorted(range(nr), key=col4row.__getitem__)
        return [col4row[r] for r in rows], rows
    return list(range(nr)), col4row


def pair(peaks: list[Peak], carbons: list[Carbon]) -> list[tuple[int, int]]:
    """Pair observed peaks with predicted carbons; returns (peak index, carbon index).

    With hydrogen counts on all peaks and matching class sizes, both sides are sorted within each
    class. Otherwise the assignment with the smallest total deviation is used, in which a wrong
    hydrogen count costs 1000 ppm.
    """
    if peaks and all(h is not None for _, h in peaks):
        by_h_obs: dict[int, list[int]] = {}
        by_h_pred: dict[int, list[int]] = {}
        for i in sorted(range(len(peaks)), key=lambda i: peaks[i][0]):
            by_h_obs.setdefault(peaks[i][1], []).append(i)
        for j in sorted(range(len(carbons)), key=lambda j: carbons[j][0]):
            by_h_pred.setdefault(carbons[j][2], []).append(j)
        if {h: len(x) for h, x in by_h_obs.items()} == {h: len(x) for h, x in by_h_pred.items()}:
            return [ij for h in sorted(by_h_obs) for ij in zip(by_h_obs[h], by_h_pred[h], strict=True)]
    observed = np.array([shift for shift, _ in peaks])
    predicted = np.array([q[0] for q in carbons])
    cost = np.abs(observed[:, None] - predicted[None, :])
    for i, (_, h) in enumerate(peaks):
        for j, q in enumerate(carbons):
            if h is not None and h != q[2]:
                cost[i, j] += 1000.0
    return list(zip(*linear_sum_assignment(cost), strict=True))


def _student_t_logpdf(error: np.ndarray, scale: np.ndarray, nu: float) -> np.ndarray:
    z = error / scale
    constant = math.lgamma((nu + 1) / 2) - math.lgamma(nu / 2) - 0.5 * math.log(nu * math.pi)
    return constant - np.log(scale) - (nu + 1) / 2 * np.log1p(z * z / nu)


def log_evidence(
    peaks: list[Peak], carbons: list[Carbon], pairs: list[tuple[int, int]], params: dict
) -> float:
    """Log evidence of one candidate; ``params`` is the ``scoring.json`` next to the model."""
    if not pairs:
        return NO_EVIDENCE
    kappa, nu = params["kappa"], params["nu"]
    error = np.array([peaks[i][0] - carbons[j][0] for i, j in pairs])
    # The worse of both scales counts: a wide model sigma must never improve a candidate.
    value = np.minimum(
        _student_t_logpdf(error, kappa * np.array([carbons[j][3] for _, j in pairs]), nu),
        _student_t_logpdf(error, kappa * np.array([carbons[j][1] for _, j in pairs]), nu),
    )
    total = float(value.sum())
    # Errors within one molecule are correlated; "sqrt" keeps large molecules from being overconfident.
    return total * math.sqrt(15.0 / len(pairs)) if params["norm"] == "sqrt" else total


def check_params(params: dict) -> dict:
    """Refuse scoring parameters that use options this port does not implement."""
    unsupported = params.get("mode") != "guarded" or params.get("eps") or params.get("offset")
    if unsupported or params.get("norm") not in ("sum", "sqrt"):
        raise ValueError("the scoring parameters use options this service does not implement")
    return params


def posterior(evidence: list[float], params: dict) -> list[float]:
    """Relative probability of each candidate, given that one of them is right."""
    x = np.array(evidence, dtype=float) / params["T"]
    p = np.exp(x - x.max())
    return (p / p.sum()).tolist()
