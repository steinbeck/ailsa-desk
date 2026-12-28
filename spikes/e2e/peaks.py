#!/usr/bin/env python3
"""Where should peaks be, and where are they in the picture? Reads the data with nmrglue, not with our core.

peaks.py plan DATA_DIR OUT.json            strongest isolated points as data indices
peaks.py check PLAN.json SHOTS_DIR OUT.json DATA_DIR  ink in each shot against the computed area
"""
import json, sys
import numpy as np


def plan(data, out):
    import nmrglue as ng
    v = ng.bruker.read_pdata(f"{data}/pdata/1")[1]
    a = np.abs(v); b = a.copy(); picks = []
    while len(picks) < 12:
        j, i = np.unravel_index(int(b.argmax()), b.shape)
        b[max(0, j - 24): j + 25, max(0, i - 24): i + 25] = 0
        if 30 < i < v.shape[1] - 30 and 30 < j < v.shape[0] - 30:
            picks.append({"i": int(i), "j": int(j), "v": float(v[j, i])})
    # Every local maximum down to a tenth of the strongest one: none may vanish in the overview.
    b, top = a.copy(), []
    while len(top) < 80 and b.max() > a.max() * 0.04:
        j, i = np.unravel_index(int(b.argmax()), b.shape)
        b[max(0, j - 6): j + 7, max(0, i - 6): i + 7] = 0; top.append({"i": int(i), "j": int(j), "v": float(v[j, i])})
    json.dump({"isolated": picks, "all": top}, open(out, "w"))


def overview(planfile, shotsfile):
    """How many maxima leave ink within 1.5 device pixels of their place when the whole spectrum is shown?"""
    from PIL import Image
    for s in json.load(open(shotsfile)):
        im = np.asarray(Image.open(s["file"]).convert("RGB")).astype(float); k = im.shape[1] / s["innerWidth"]
        ink = im.max(2) - im.min(2) > 25; vw, pl = s["state"]["view"], s["state"]["plot"]; n = 0; peaks = json.load(open(planfile))["all"]
        for p in peaks:
            x = (pl["left"] + pl["width"] / 2 + (p["i"] - vw["cx"]) / vw["sx"]) * k; y = (pl["top"] + pl["height"] / 2 - (p["j"] - vw["cy"]) / vw["sy"]) * k
            n += bool(ink[max(0, int(y - 1.5)): int(y + 1.5) + 1, max(0, int(x - 1.5)): int(x + 1.5) + 1].any())
        s["result"] = [n, len(peaks)]; print(json.dumps({s["name"]: s["result"]}))


def check(planfile, shots, out, data):
    """Truth: the bilinear surface through the measured points, evaluated here with NumPy. Where is it above the lowest
    contour, and does the picture show ink exactly there? Compared are the edges of both areas, in device pixels."""
    from PIL import Image
    rows = []
    for s in json.load(open(f"{shots}/shots.json")):
        st, pk = s["state"], s["peak"]
        im = np.asarray(Image.open(f"{shots}/{s['file']}").convert("RGB")).astype(float)
        k = im.shape[1] / s["innerWidth"]  # device pixels per CSS pixel, taken from the picture itself
        vw, pl = st["view"], st["plot"]
        ox, oy = pl["left"] + pl["width"] / 2, pl["top"] + pl["height"] / 2
        x, y = (ox + (pk["i"] - vw["cx"]) / vw["sx"]) * k, (oy - (pk["j"] - vw["cy"]) / vw["sy"]) * k
        r = int(round(s["radius"] * k)); x0, y0, n = int(x) - r, int(y) - r, 2 * r + 1
        sub = 2 if s["close"] else 8
        gx, gy = (np.arange(n * sub) + 0.5) / sub + x0, (np.arange(n * sub) + 0.5) / sub + y0
        i, j = vw["cx"] + (gx / k - ox) * vw["sx"], vw["cy"] - (gy / k - oy) * vw["sy"]
        i0, j0 = np.floor(i).astype(int), np.floor(j).astype(int); fi, fj = i - i0, (j - j0)[:, None]
        sg = ng_signed(data)
        q = lambda a, b: sg[np.clip(b, 0, sg.shape[0] - 1)][:, np.clip(a, 0, sg.shape[1] - 1)]
        z = np.abs((q(i0, j0) * (1 - fi) + q(i0 + 1, j0) * fi) * (1 - fj) + (q(i0, j0 + 1) * (1 - fi) + q(i0 + 1, j0 + 1) * fi) * fj)
        yy, xx = np.nonzero(z >= st["base"])
        want = [gx[xx.min()], gx[xx.max()], gy[yy.min()], gy[yy.max()]] if len(xx) else None
        cut = im[y0: y0 + n, x0: x0 + n]; ink = cut.max(2) - cut.min(2) > 60  # contours are coloured, text and axes grey
        row = {"mode": s["mode"], "i": pk["i"], "j": pk["j"], "k": k, "want": want and [round(float(w), 2) for w in want]}
        if ink.any() and want:
            yy, xx = np.nonzero(ink); got = [xx.min() + x0 + 0.5, xx.max() + x0 + 0.5, yy.min() + y0 + 0.5, yy.max() + y0 + 0.5]
            row |= {"got": [float(g) for g in got], "dx": round(float(got[0] + got[1] - want[0] - want[1]) / 2, 2), "dy": round(float(got[2] + got[3] - want[2] - want[3]) / 2, 2)}
        rows.append(row)
    sums = {}
    for mode in sorted({r["mode"] for r in rows}):
        rs = [r for r in rows if r["mode"] == mode]; hit = [r for r in rs if "dx" in r]
        off = [round(max(abs(r["dx"]), abs(r["dy"])) / r["k"], 2) for r in hit]  # CSS pixels
        sums[mode] = {"peaks": len(rs), "visible": len(hit), "within1px": int(sum(o <= 1 for o in off)), "worst": max(off, default=None)}
    json.dump({"summary": sums, "rows": rows}, open(out, "w"), indent=1)
    print(json.dumps(sums))


def ng_signed(data, cache={}):
    if data not in cache:
        import nmrglue as ng
        cache[data] = ng.bruker.read_pdata(f"{data}/pdata/1")[1]
    return cache[data]


{"plan": plan, "check": check, "overview": overview}[sys.argv[1]](*sys.argv[2:])
