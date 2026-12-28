"""Compares own spectra with those the spectrometer software left in the same data set.

    python vendor.py <arrays binary> <work folder> <experiment folder> ...

For every experiment: the residual after a common scale, position and height of the strongest lines with the vendor's own settings,
and the phase error of the automatic phase at the strongest five lines. Prints a table; nothing is tuned here.
"""
import itertools
import json
import subprocess
import sys

import numpy as np

from bruker import Bruker, number


def run(binary, what, case, recipe, out):
    json.dump(recipe, open(f"{case}/recipe.json", "w"))
    r = subprocess.run([binary, what, case, f"{case}/recipe.json", out], capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(r.stderr.strip().splitlines()[-1][:200])
    meta = json.load(open(f"{out}/meta.json"))
    shape = [a["size"] for a in meta["axes"]]
    return np.fromfile(f"{out}/re.f64", "<f8").reshape(shape), meta, r.stdout


def top(values, count, gap):
    """Strongest separate points, highest first."""
    v = np.abs(values)
    peak = np.ones(v.shape, bool)
    for d in range(v.ndim):
        for o in (-1, 1):
            peak &= v >= np.roll(v, o, axis=d)
    v = np.where(peak, v, 0)
    smallest = 0.02 * v.max()
    found = []
    for _ in range(count):
        i = np.unravel_index(np.argmax(v), v.shape)
        if v[i] < smallest:
            break
        found.append(i)
        v[tuple(slice(max(0, k - g), k + g + 1) for k, g in zip(i, gap))] = 0
    return found


def refine(values, i, reach):
    """Interpolated position and height of the extremum nearest to i, at most `reach` points away."""
    around = [range(max(1, k - r), min(n - 1, k + r + 1)) for k, r, n in zip(i, reach, values.shape)]
    v = np.abs(values)
    best = None
    for j in itertools.product(*around):
        near = v[tuple(slice(k - 1, k + 2) for k in j)]
        if near.size and v[j] >= near.max():
            away = sum(((k - m) / max(r, 1)) ** 2 for k, m, r in zip(j, i, reach))
            if best is None or away < best[0]:
                best = (away, j)
    j = list(best[1]) if best else list(i)
    position, height = [], values[tuple(j)]
    for d, k in enumerate(j):
        if 0 < k < values.shape[d] - 1:
            a, b, c = (values[tuple(j[:d] + [k + o] + j[d + 1:])] for o in (-1, 0, 1))
            q = a - 2 * b + c
            position.append(k + (0.5 * (a - c) / q if q else 0.0))
        else:
            position.append(float(k))
    return position, height


def main():
    binary, work, folders = sys.argv[1], sys.argv[2], sys.argv[3:]
    print("| data | pulse | mode | residual | position (measured points) | position (ppm) | height | lines | phase error 5 lines | sign | vendor also did |")
    print("|---" * 11 + "|")
    for folder in folders:
        name = "/".join(folder.rstrip("/").split("/")[-2:])
        try:
            b = Bruker(folder)
            if b.vendor is None:
                continue
            case = f"{work}/{name.replace('/', '_').replace(' ', '_')}"
            b.export(case)
            recipe = b.recipe()
            mine, meta, _ = run(binary, "process", case, recipe, f"{case}/own")
            v = b.vendor
            scale = (mine * v).sum() / (mine * mine).sum()
            residual = np.linalg.norm(v - scale * mine) / np.linalg.norm(v)
            gap = [max(3, n // 200) for n in v.shape]
            # points of the matrix per measured point
            raw = b.raw.shape[-1] / 2
            fine = [v.shape[-1] / raw]
            if b.two:
                used = recipe["dims"][0].get("points", b.raw.shape[0])
                fine.insert(0, v.shape[0] / (used if b.mode == "qf" else used / 2))
            reach = [max(1, round(f)) for f in fine]
            lines = top(v, 20 if v.ndim == 1 else 10, gap)
            shifts, heights = [], []
            for i in lines:
                (p, h), (q, g) = refine(v, i, [1] * v.ndim), refine(mine, i, reach)
                shifts.append(np.abs(np.array(p) - np.array(q)))
                heights.append(g * scale / h)
            shifts = np.max(shifts, axis=0)
            measured = " ".join(f"{s / max(f, 1):.2f}" for s, f in zip(shifts, fine))
            heights = np.array(heights) / np.median(heights)
            steps = [abs(a["step"]) for a in meta["axes"]]
            # the axis itself: position of the first point against OFFSET
            offsets = [number(p, "OFFSET") for p in ([b.proc2s] if b.two else []) + [b.procs]]
            axis = max(abs(a["first"] - o) / abs(a["step"]) for a, o in zip(meta["axes"], offsets))
            sign = phase = "-"
            if not all(d["magnitude"] for d in recipe["dims"]):
                turned, _, text = run(binary, "auto", case, recipe, f"{case}/auto")
                auto = json.loads(text)
                sign = auto["sign"]
                errors = []
                for i in top(v, 5, gap):
                    total = 0.0
                    for d, k, n, r in zip(auto["dims"], i, v.shape, recipe["dims"]):
                        if not r["magnitude"]:
                            x = k / n
                            total += d["phase0"] + d["phase1"] * x - r["phase0"] - r["phase1"] * x
                    errors.append((total + 90) % 180 - 90)
                over = np.sign((turned * v).sum())
                phase = " ".join(f"{e:+.1f}" for e in errors) + ("" if over > 0 else " (opposite sign)")
            print(f"| {name} | {b.pulse} | {b.mode} | {residual:.4f} | {measured} (axis {axis:.3f}) |"
                  f" {' '.join(f'{s * t:.4f}' for s, t in zip(shifts, steps))} | {heights.min():.3f}..{heights.max():.3f} | {len(lines)} | {phase} | {sign} |"
                  f" {', '.join(b.remarks())} |", flush=True)
        except Exception as e:  # a comparison that cannot be made is a line of the table, not the end
            print(f"| {name} | | | failed: {type(e).__name__} {e} |", flush=True)


main()
