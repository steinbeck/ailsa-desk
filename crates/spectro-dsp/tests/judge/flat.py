"""Mean of the signal-free regions before and after baseline correction, in standard deviations of the noise.

    python flat.py <arrays binary> <work folder> <1D experiment> ...

Signal-free regions are found here by other means than in the crate: points where no line contributes more than 0.3 standard
deviations, counting each line with a Lorentzian foot of its own width. The outermost 3 % on each side are left out: there the receiver
filter bends the spectrum, which is not a baseline and not what the correction is for.
"""
import json
import subprocess
import sys

import numpy as np
from scipy.ndimage import median_filter

from bruker import Bruker


def free(y):
    n = y.size
    fast = y - median_filter(y, size=max(n // 200, 5) | 1, mode="nearest")
    parts = np.array_split(fast, 64)
    sigma = np.percentile([1.4826 * np.median(np.abs(p - np.median(p))) for p in parts], 25)
    mask = np.ones(n, bool)
    mask[: n * 3 // 100] = mask[-n * 3 // 100 :] = False
    a = np.abs(fast)
    tops = np.nonzero((a[1:-1] > 6 * sigma) & (a[1:-1] >= a[:-2]) & (a[1:-1] >= a[2:]))[0] + 1
    for i in tops[np.argsort(-a[tops])]:
        half = a[i] / 2
        left = np.argmax(a[max(0, i - 400) : i + 1][::-1] < half)
        right = np.argmax(a[i : i + 401] < half)
        reach = int(np.ceil(max(min(left or right, right or left), 1) * np.sqrt(a[i] / (0.3 * sigma))))
        mask[max(0, i - reach) : i + reach + 1] = False
    return mask, sigma


print("| data | free points | none | polynomial 5 | smooth 1e6 | worst sixteenth: none | polynomial 5 | smooth 1e6 |\n|---|---|---|---|---|---|---|---|")
for folder in sys.argv[3:]:
    b = Bruker(folder)
    if b.two or b.vendor is None:
        continue
    case = f"{sys.argv[2]}/flat"
    b.export(case)
    means, worst = [], []
    mask = None
    for baseline in (dict(method="none"), dict(method="polynomial", order=5), dict(method="smooth", stiffness=1e6)):
        recipe = b.recipe() | dict(baseline=baseline)
        json.dump(recipe, open(f"{case}/recipe.json", "w"))
        if subprocess.run([sys.argv[1], "auto", case, f"{case}/recipe.json", f"{case}/out"], capture_output=True).returncode:
            break
        y = np.fromfile(f"{case}/out/re.f64", "<f8")
        if mask is None:
            mask, sigma = free(y)
        means.append(y[mask].mean() / sigma)
        parts = [y[s][mask[s]].mean() / sigma for s in np.array_split(np.arange(y.size), 16) if mask[s].sum() > 100]
        worst.append(max(parts, key=abs) if parts else np.nan)
    if len(means) == 3 and mask.sum() > 500:
        name = "/".join(folder.rstrip("/").split("/")[-2:])
        print(f"| {name} | {mask.mean():.2f} | " + " | ".join(f"{m:+.2f}" for m in means + worst) + " |", flush=True)
