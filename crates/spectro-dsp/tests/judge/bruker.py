"""Reads Bruker data sets into plain arrays, independently of the Rust readers (NumPy only)."""
import json
import os
import re

import numpy as np

# Delay of the digital filter in points for old instruments: DSPFVS -> DECIM -> points (nmrglue, BSD-3-Clause).
DELAY = {
    10: {2: 44.75, 3: 33.5, 4: 66.625, 6: 59.0833, 8: 68.5625, 12: 60.375, 16: 69.5313, 24: 61.0208, 32: 70.0156,
         48: 61.3438, 64: 70.2578, 96: 61.5052, 128: 70.3789},
    11: {2: 46.0, 3: 36.5, 4: 48.0, 6: 50.1667, 8: 53.25, 12: 69.5, 16: 72.25, 24: 70.1667, 32: 72.75, 48: 70.5,
         64: 73.0, 96: 70.6667, 128: 72.5},
    12: {2: 46.311, 3: 36.53, 4: 47.87, 6: 50.229, 8: 53.289, 12: 69.551, 16: 71.6, 24: 70.184, 32: 72.138, 48: 70.528,
         64: 72.348, 96: 70.7, 128: 72.524},
}
ENCODING = {1: "qf", 2: "qsec", 3: "tppi", 4: "states", 5: "states_tppi", 6: "echo_antiecho"}
KIND = [("hmbc", "hmbc"), ("inv4gplp", "hmbc"), ("inv4lplr", "hmbc"), ("hsqc", "hsqc"), ("hmqc", "hmqc"), ("inv4", "hmqc"),
        ("invb", "hmqc"), ("cosy", "cosy"), ("roesy", "roesy"), ("noesyg", "noesy"), ("dept135", "dept135"), ("dept90", "dept90"),
        ("apt", "apt")]


def parameters(path):
    """JCAMP-like parameter file as a dictionary of strings."""
    text = open(path, errors="replace").read()
    return {m[1]: m[2].strip() for m in re.finditer(r"##\$(\w+)=\s*([^\n]*(?:\n(?!##|\$\$)[^\n]*)*)", text)}


def number(p, key, default=0.0):
    try:
        return float(p[key])
    except (KeyError, TypeError, ValueError):
        return default


class Bruker:
    """One experiment folder: `raw` rows of integers, parameters, and the spectrum of the vendor in pdata/1."""

    def __init__(self, folder, pdata="1"):
        self.folder = folder
        a = self.acqus = parameters(f"{folder}/acqus")
        self.two = os.path.exists(f"{folder}/ser")
        kind = {"0": "i4", "2": "f8"}[a.get("DTYPA", "0")]
        order = "<" if a["BYTORDA"] == "0" else ">"
        raw = np.fromfile(f"{folder}/{'ser' if self.two else 'fid'}", dtype=order + kind).astype(float)
        td = int(a["TD"])
        if self.two:
            b = self.acqu2s = parameters(f"{folder}/acqu2s")
            block = 256 if kind == "i4" else 128
            row = td if raw.size == td * int(b["TD"]) else -(-td // block) * block
            raw = raw[: raw.size // row * row].reshape(-1, row)[: int(b["TD"]), :td]
            measured = np.nonzero(np.abs(raw).sum(axis=1))[0]
            raw = raw[: measured.max() + 1]
        self.raw = raw
        self.sequential = a["AQ_mod"] in ("0", "2")
        delay = number(a, "GRPDLY", -1)
        if delay <= 0:
            delay = DELAY.get(int(number(a, "DSPFVS")), {}).get(int(number(a, "DECIM")), 0.0)
        self.delay = delay
        self.width = number(a, "SW_h")
        p = f"{folder}/pdata/{pdata}"
        self.procs = parameters(f"{p}/procs") if os.path.exists(f"{p}/procs") else None
        self.proc2s = parameters(f"{p}/proc2s") if os.path.exists(f"{p}/proc2s") else None
        self.vendor = self.vendor_im = None
        if self.procs:
            order = "<" if self.procs["BYTORDP"] == "0" else ">"
            kind = {"0": "i4", "2": "f8"}[self.procs.get("DTYPP", "0")]
            scale = 2.0 ** number(self.procs, "NC_proc")

            def spectrum(name):
                f = f"{p}/{name}"
                return np.fromfile(f, dtype=order + kind).astype(float) * scale if os.path.exists(f) else None

            if self.two:
                v = spectrum("2rr")
                if v is not None:
                    n2, n1 = int(self.procs["SI"]), int(self.proc2s["SI"])
                    x2, x1 = int(number(self.procs, "XDIM")) or n2, int(number(self.proc2s, "XDIM")) or n1
                    v = v.reshape(n1 // x1, n2 // x2, x1, x2).transpose(0, 2, 1, 3).reshape(n1, n2)
                self.vendor = v
            else:
                self.vendor, self.vendor_im = spectrum("1r"), spectrum("1i")

    @property
    def mode(self):
        return ENCODING.get(int(number(self.acqu2s, "FnMODE")), "qf") if self.two else "1d"

    @property
    def pulse(self):
        return self.acqus.get("PULPROG", "").strip("<>")

    def axis(self, size, width, acqu, proc, step, **more):
        sf = number(proc or {}, "SF", number(acqu, "BF1"))
        return dict(size=size, domain="time", unit="seconds", first=0.0, step=step, nucleus=acqu.get("NUC1", "").strip("<>"),
                    reference_mhz=sf, width_hz=width, centre_ppm=(number(acqu, "SFO1") - sf) / sf * 1e6, group_delay=None,
                    encoding=None) | more

    def export(self, folder):
        """Writes the raw data as the case format of `examples/arrays.rs`."""
        os.makedirs(folder, exist_ok=True)
        for f in ("re.f64", "im.f64", "meta.json"):
            if os.path.exists(f"{folder}/{f}"):
                os.remove(f"{folder}/{f}")
        raw = self.raw
        if self.sequential:
            raw.astype("<f8").tofile(f"{folder}/re.f64")
            f2 = self.axis(raw.shape[-1], self.width, self.acqus, self.procs, 0.5 / self.width, encoding="qsec")
        else:
            raw[..., ::2].astype("<f8").tofile(f"{folder}/re.f64")
            raw[..., 1::2].astype("<f8").tofile(f"{folder}/im.f64")
            f2 = self.axis(raw.shape[-1] // 2, self.width, self.acqus, self.procs, 1 / self.width, group_delay=self.delay or None)
        axes = [f2]
        if self.two:
            w = number(self.acqu2s, "SW_h")
            axes.insert(0, self.axis(raw.shape[0], w, self.acqu2s, self.proc2s, 1 / w, encoding=self.mode))
        name = self.pulse.lower()
        kind = next((k for n, k in KIND if name.startswith(n)), "other2d" if self.two else
                    {"1H": "proton", "13C": "carbon"}.get(axes[-1]["nucleus"], "other1d"))
        experiment = dict(kind=kind, basis=name, edited=("ed" in name) if kind == "hsqc" else None, non_uniform=False, title=None,
                          solvent=None, temperature_k=None, pulse_sequence=name, spectrometer_mhz=None, scans=None,
                          instrument=None, date=None)
        json.dump(dict(axes=axes, experiment=experiment), open(f"{folder}/meta.json", "w"))

    def recipe(self):
        """The settings of the vendor's spectrum in the terms of the crate."""
        out = []
        for p in ([self.proc2s] if self.two else []) + [self.procs]:
            w, lb, gb, ssb = p.get("WDW", "0"), number(p, "LB"), number(p, "GB"), number(p, "SSB")
            if w == "2" and lb > 0:
                w = "1"  # see window.rs: with a positive LB only the exponential was applied
            window = {"1": dict(shape="exponential", hz=lb), "2": dict(shape="gaussian", lb=lb, gb=gb), "3": dict(shape="sine", ssb=ssb),
                      "4": dict(shape="sine_squared", ssb=ssb)}.get(w, dict(shape="none"))
            d = dict(window=window, size=int(p["SI"]), phase0=number(p, "PHC0"), phase1=number(p, "PHC1"), pivot=0.0,
                     magnitude=p.get("PH_mod") == "2")
            out.append(d)
        if self.two:
            td = int(number(self.proc2s, "TDeff"))
            linear_prediction = self.proc2s.get("ME_mod", "0") != "0"
            if linear_prediction:
                # LPfc continues the signal to LPBIN points
                out[0]["predict"] = int(number(self.proc2s, "LPBIN")) or td
            elif td:
                out[0]["points"] = td
            if self.mode == "qf":
                out[0]["magnitude"] = True
                out[1].update(magnitude=True, phase0=0.0, phase1=0.0)
        return dict(dims=out, baseline=dict(method="none"))

    def remarks(self):
        """What the vendor did in addition, from the audit trail."""
        path = f"{self.folder}/pdata/1/auditp.txt"
        text = open(path, errors="replace").read() if os.path.exists(path) else ""
        found = [w for w in ("abs1", "abs2", "abs", "sym", "bcm", "ptilt", "tilt", "apk") if re.search(rf"<{w}\b", text)]
        if self.two and self.proc2s and self.proc2s.get("ME_mod", "0") != "0":
            found.append("linear prediction")
        return found
