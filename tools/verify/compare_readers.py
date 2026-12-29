# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy>=1.13", "nmrglue==0.12"]
# ///
"""Compares the readers of spectro-io with independent readers on real files.

    cargo build --release -p spectro-io --example dump
    uv run tools/verify/compare_readers.py --dump target/release/examples/dump <folder or file> ...

With ailsa installed (`uv run --with "ailsa @ git+https://github.com/steinbeck/ailsa@2f5ee7a4d135"`), it is asked as well.

Each source is one laboratory's data set. For every spectrum the program checks

- values: against nmrglue, relative 1e-6 (docs/dev/tolerances.md);
- axes: first and last point against nmrglue and ailsa, half a point;
- peaks: the shift of the five strongest signals against the independent axis, half a point;
- raw data: transformed here with nothing but what the reader returned (axes, encoding, sampling), and laid over the
  vendor's spectrum of the same measurement: at most one measured point off, and a mirrored axis must fit worse. This
  judges what no other reader states: centre, width, direction of the axes and order of the rows. It compares magnitudes
  and therefore says nothing about the delay of the digital filter;
- filter delay: from the phases of the same transform against those of the vendor's spectrum, a quarter of a point;
- two-dimensional spectra: their projections against the one-dimensional spectra of the same sample;
- lists of peaks: against the spectrum in the same file;
- JCAMP-DX in one dimension, for which no independent reader states an axis: against the usual shifts of the compound
  (`KNOWN`), which have to fit better than their mirror images. An FID of a Spinsolve console is also laid over
  `spectrum.1d`, which the console wrote beside it.

The exit code is 1 if a comparison fails. `--json <file>` writes all results.
"""

import argparse
import base64
import copy
import json
import os
import re
import subprocess
import sys
import tempfile
import warnings
import zlib
from pathlib import Path
from types import SimpleNamespace

import nmrglue as ng
import numpy as np

sys.path.insert(0, str(Path(__file__).parent))

try:
    from ailsa.readers.bruker import BrukerReader
    from ailsa.readers import jcamp as ailsa_jcamp
    from ailsa.readers.jcamp import JcampReader

    # It refuses axes wider than those of its own data.
    ailsa_jcamp._assert_plausible_ppm_axis = lambda *_: None  # noqa: SLF001
except ImportError:
    BrukerReader = JcampReader = None

VALUES = 1e-6  # relative
POSITION = 0.5  # points
warnings.filterwarnings("ignore")


class Spectrum:
    """What the reader returned for one find."""

    def __init__(self, folder: Path, number: int):
        self.head = json.loads((folder / f"{number}.json").read_text())
        self.find = self.head["find"]
        self.error = self.head.get("error")
        if self.error:
            return
        self.axes = self.head["axes"]
        numbers = np.fromfile(folder / f"{number}.f64", dtype="<f8")
        shape = [a["size"] for a in self.axes]
        n = int(np.prod(shape))
        self.data = numbers[:n].reshape(shape)
        rest = numbers[n:]
        if self.head["has_im"]:
            self.data = self.data + 1j * rest[:n].reshape(shape)
            rest = rest[n:]
        self.x = rest if self.head["has_x"] else None

    @property
    def name(self) -> str:
        return " ".join(p for p in (self.find["path"] or ".", self.find["part"]) if p)

    def is_time(self) -> bool:
        return self.axes[-1]["domain"] == "time"


def read_all(dump: str, source: Path) -> list[Spectrum]:
    with tempfile.TemporaryDirectory(prefix="compare-") as folder:
        subprocess.run([dump, str(source), folder], check=True, stdout=subprocess.DEVNULL)
        count = len(list(Path(folder).glob("*.json")))
        return [Spectrum(Path(folder), i) for i in range(count)]


def place(axis: dict, index: float) -> float:
    return axis["first"] + index * axis["step"]


# --- independent readers ------------------------------------------------------------------------------------------------


def bruker_peer(root: Path, s: Spectrum):
    """Data and ppm axes as nmrglue reads them; the axes are None for raw data."""
    folder = root / s.find["path"]
    part = s.find["part"]
    if part.split("/")[-1] in ("fid", "ser"):
        dic, data = ng.bruker.read(str(folder), bin_file=part, read_pulseprogram=False)
        if part == "ser":
            # Rows beyond the stated number are left over from an earlier use of the file.
            data = data.reshape(-1, data.shape[-1])[: dic.get("acqu2s", {}).get("TD") or None]
        exponent = dic["acqus"].get("NC", 0)
        # The reader applies the exponent of the raw data, nmrglue leaves it to the user.
        return data * 2.0 ** min(exponent, 0), None
    dic, data = ng.bruker.read_pdata(str(folder / part), scale_data=True)
    # `guess_udic` takes the axes from the parameters of the acquisition, so they are independent of OFFSET.
    udic = ng.bruker.guess_udic(dic, data)
    axes = [ng.fileiobase.uc_from_udic(udic, d).ppm_scale() for d in range(data.ndim)]
    return data, axes


def bruker_ailsa(root: Path, s: Spectrum):
    if BrukerReader is None or s.find["part"] != "pdata/1":
        return None
    folder = root / s.find["path"]
    try:
        if len(s.axes) == 1:
            r = BrukerReader.read_1d(folder)
            return r.data, [r.ppm_scale]
        r = BrukerReader.read_2d(folder)
        return r.data, [r.f1_ppm_scale, r.f2_ppm_scale]
    except Exception as problem:  # noqa: BLE001 - whatever it is, this peer has no answer
        return f"ailsa: {type(problem).__name__}: {problem}"


def jcamp_tables(path: Path) -> list[tuple[list[str], list[str]]]:
    """Header lines and tables of each block, cut out with nothing but a search for labels."""
    text = path.read_bytes().decode("latin-1").replace("\r\n", "\n")
    blocks = []
    for block in re.split(r"(?m)^##TITLE", text)[1:]:
        tables = re.findall(r"(?ms)^##(?:XYDATA|DATA ?TABLE)=(.*?)(?=^##)", block)
        if tables:
            blocks.append((block.split("\n"), tables))
    return blocks


def jcamp_peer(path: Path, s: Spectrum):
    """Tables decoded by nmrglue. It has no opinion on the axis: its `guess_udic` leaves the centre of JCAMP-DX data open."""
    blocks = jcamp_tables(path)
    if not blocks:
        return "no table found", None
    number = int(s.find["part"].split()[1]) if s.find["part"] else 1
    # Count only blocks with tables before this one: peak lists have numbers of their own.
    titles = re.split(r"(?m)^##TITLE", path.read_bytes().decode("latin-1").replace("\r\n", "\n"))[1:]
    with_data = [t for t in titles if re.search(r"(?m)^##(XYDATA|DATA ?TABLE|PEAK ?TABLE|XYPOINTS)=", t)]
    header, tables = [b for b in blocks if "\n".join(b[0]) == with_data[number - 1]][0]
    real = [t for t in tables if "I..I" not in t.split("\n")[0]]
    imag = [t for t in tables if "I..I" in t.split("\n")[0]]

    def decode(table: str) -> np.ndarray:
        lines = [line for line in table.split("\n") if line.strip() and not line.startswith("$$")]
        return np.asarray(ng.jcampdx._parse_data("\n".join(lines))[0], dtype=float)  # noqa: SLF001

    re_part = np.vstack([decode(t) for t in real]).squeeze()
    fields = {l.split("=")[0].replace(" ", ""): l.split("=", 1)[1] for l in header if l.startswith("##") and "=" in l}
    if "##XYDATA" in fields:
        factors = [float(fields.get("##YFACTOR", 1))] * 2
    else:
        first = next(l for l in header if l.startswith("##FACTOR"))
        by_symbol = dict(zip([w.strip() for w in fields["##SYMBOL"].split(",")], first.split("=")[1].split(",")))
        factors = [float(by_symbol.get("R", by_symbol.get("Y", 1))), float(by_symbol.get("I", 1))]
    data = re_part * factors[0]
    if imag:
        data = data + 1j * np.vstack([decode(t) for t in imag]).squeeze() * factors[1]
    return data, None


def pairs_peer(path: Path, s: Spectrum) -> np.ndarray:
    """Positions and values of a table of pairs, read line by line. nmrglue knows neither UTF-16 nor pairs."""
    raw = path.read_bytes()
    text = raw.decode("utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "latin-1")
    tables = []
    for block in re.split(r"(?m)^## ?TITLE", text)[1:]:
        fields = dict(re.findall(r"(?m)^## ?([^=\n]*?) ?= ?(.*?)\s*$", block))
        if match := re.search(r"(?ms)^## ?XY(?:DATA|POINTS) ?= ?\(XY\.\.XY\)\s*?\n(.*?)^##", block):
            rows = [[float(v) for v in re.split(r"[,;\s]+", line.strip())] for line in match[1].splitlines() if line.strip()]
            tables.append(np.asarray(rows) * [float(fields.get("XFACTOR", 1)), float(fields.get("YFACTOR", 1))])
    number = int(s.find["part"].split()[1]) if s.find["part"] else 1
    return tables[number - 1]


def compare_pairs(path: Path, s: Spectrum):
    peer = pairs_peer(path, s)
    x = s.x if s.x is not None else place(s.axes[0], np.arange(s.axes[0]["size"]))
    yield "values/line by line", *compare_values(s.data.real, peer[:, 1])
    if len(x) == len(peer):
        far = float(np.max(np.abs(x - peer[:, 0])))
        yield "positions/line by line", s.axes[0]["unit"] == "nanometre" and far < 1e-6, f"largest difference {far:.1e} nm"
    else:
        yield "positions/line by line", False, f"{len(x)} positions against {len(peer)}"


# Usual shifts of the substances in the test data, good to a few tenths of a ppm. That does not prove a reference, but it shows
# an axis that is mirrored, too wide or displaced.
KNOWN = {
    "jcamp-aspirin": {"1H": [2.35, 7.1, 7.3, 7.6, 8.1], "13C": [21.0, 122.3, 124.0, 126.2, 132.5, 134.9, 151.3, 169.8]},
    "jcamp-ethylbenzene": {"1H": [1.25, 2.65, 7.2]},
    "jcamp-furfural-ilmenau": {"1H": [6.6, 7.25, 7.7], "13C": [112.6, 121.0, 148.1, 153.0, 177.7]},
    "jcamp-menthol-nmrprocess": {"1H": [0.81, 0.92, 1.42, 1.62, 1.97, 2.17, 3.41]},
    "jcamp-nanalysis": {"1H": [0.9, 1.5, 2.45, 3.7, 7.15]},  # ibuprofen
    "jcamp-oxford-instruments": {"1H": [1.28, 1.87, 4.18, 5.85, 6.97]},  # ethyl crotonate
    # Ibuprofen with TMS. The file puts 0 ppm at the transmitter, 13.4 ppm above TMS, and the reader says that it names no standard.
    "jcamp-sqz-qmagnetics": {"1H": [s - 13.4 for s in (0.0, 0.9, 1.5, 2.45, 7.15)]},
}


def compare_known(source: str, s: Spectrum) -> tuple[bool | None, str] | None:
    """Has the spectrum lines where the substance has its signals, and fewer where their mirror images would lie?"""
    axis = s.axes[0]
    lines = KNOWN.get(source, {}).get(axis["nucleus"])
    if not lines or len(s.axes) > 1 or s.x is not None:
        return None
    if s.is_time():
        if axis["centre_ppm"] is None:
            return False, "the axis has no centre"
        y, f = transform_direct(s.data, axis, 4 * axis["size"])
        y, x = np.abs(y), shifts(axis, f)
        middle = axis["centre_ppm"]
    else:
        y, x = np.abs(s.data), place(axis, np.arange(axis["size"]))
        middle = (x[0] + x[-1]) / 2
    if axis["unit"] not in ("ppm", "seconds"):
        return False, f"the axis is in {axis['unit']}"
    peaks = x[y > max(8 * np.median(y), 0.01 * y.max())]
    allowed = 0.25 if axis["nucleus"] == "1H" else 1.5

    def hits(places):
        return sum(bool(np.any(np.abs(peaks - p) <= allowed)) for p in places)

    own, turned = hits(lines), hits([2 * middle - p for p in lines])
    text = f"{own} of {len(lines)} usual shifts have a line within {allowed} ppm (mirrored: {turned}), axis from {x.max():.1f} to {x.min():.1f} ppm"
    return own >= 0.8 * len(lines) and own > turned, text


def spinsolve_spectrum(root: Path) -> SimpleNamespace | None:
    """The spectrum the console made itself: 32 bytes of head, shifts, then real and imaginary part, all 32-bit numbers. In the
    test data it lies in a folder of its own."""
    places = [root / "spectrum.1d", root.parent / root.name.removeprefix("jcamp-") / "spectrum.1d"]
    path = next((p for p in places if p.is_file()), None)
    if path is None or not path.read_bytes().startswith(b"SORPATAD"):
        return None
    numbers = np.frombuffer(path.read_bytes()[32:], dtype="<f4").astype(float)
    n = numbers.size // 3
    x, y = numbers[:n], numbers[n::2] + 1j * numbers[n + 1 :: 2]
    axis = {"unit": "ppm", "first": x[0], "step": (x[-1] - x[0]) / (n - 1), "size": n, "centre_ppm": (x[0] + x[-1]) / 2}
    return SimpleNamespace(axes=[axis], data=y, name=path.name)


def jcamp_ailsa(path: Path, s: Spectrum):
    if JcampReader is None or s.find["part"]:
        return None
    try:
        r = JcampReader.read(path)
        if len(s.axes) == 1:
            return r.data, [r.ppm_scale]
        return r.data, [r.f1_ppm_scale, r.f2_ppm_scale]
    except Exception as problem:  # noqa: BLE001
        return f"ailsa: {type(problem).__name__}: {problem}"


# Varian, JEOL and NMRPipe: nmrglue returns the numbers with the signs of the file, the reader with those defined at `Block`
# and `Encoding2D` in crates/spectro-io/src/data.rs. The peers return the data as they are; `compare_signs` says which of the
# allowed changes connects the two. Whether that change is right is judged by the comparison with processed spectra.


def varian_peer(root: Path, s: Spectrum):
    folder = root / s.find["path"]
    dic, data = ng.varian.read(str(folder), as_2d=True)
    p = {k: v["values"] for k, v in dic["procpar"].items()}
    if s.find["part"]:
        row = int(s.find["part"].split()[1]) - 1
        data = data[row]

    def number(name):
        try:
            return float(p[name][0])
        except (KeyError, ValueError):
            return None

    # The centre from the frequency of the transmitter; the reader takes it from the reference line (`rfl`, `rfp`). Home-made
    # experiments may leave the reference of another nucleus in the parameters, then there is nothing to compare with.
    def axis(width, zero, channels):
        zero = number(zero)
        near = [f for f in map(number, channels) if f and zero and abs(f / zero - 1) < 2e-3]
        fits = near and abs(near[0] / s.axes[0 if width == "sw1" else -1]["reference_mhz"] - 1) < 2e-3
        return {"width": number(width), "mhz": zero, "centre": (near[0] - zero) / zero * 1e6} if fits else None

    axes = [axis("sw", "reffrq", ["sfrq"])]
    if len(s.axes) == 2:
        axes.insert(0, axis("sw1", "reffrq1", ["sfrq", "dfrq", "dfrq2"]))
    return data, axes


def jeol_tiles(path: Path, h: dict) -> np.ndarray:
    """The real part of a processed matrix, read here: tiles of 32 by 32 values, one section after the other."""
    columns, rows = h["data_points"][:2]
    values = np.frombuffer(path.read_bytes(), "<f8", rows * columns, h["data_start"])
    return values.reshape(rows // 32, columns // 32, 32, 32).transpose(0, 2, 1, 3).reshape(rows, columns)


def jeol_peer(path: Path, s: Spectrum):
    dic, data = ng.jeol.read(str(path))
    h = dic["header"]
    if len(s.axes) == 2 and not s.is_time():
        # nmrglue gives the two parts of the slow dimension as pairs of rows, and nothing at all for a matrix that is only real.
        data = data[::2].real if len(data) == 2 * h["data_points"][1] else jeol_tiles(path, h)
    axes = []
    for d, own in enumerate(s.axes):
        i = len(s.axes) - 1 - d
        if own["domain"] == "frequency":
            first, last = h["data_axis_start"][i], h["data_axis_stop"][i]
            axes.append(np.linspace(first, last, h["data_offset_stop"][i] - h["data_offset_start"][i] + 1))
        else:
            letter = "xy"[i]
            u = {k: dic["parameters"].get(f"{letter}_{k}") for k in ("sweep", "offset")}
            axes.append({"width": u["sweep"], "mhz": h["base_freq"][i], "centre": u["offset"]})
    return data, axes


def nmrpipe_peer(path: Path, s: Spectrum):
    dic, data = ng.pipe.read(str(path))
    axes = [ng.pipe.make_uc(dic, data, d).ppm_scale() for d in range(data.ndim)]
    if data.ndim == 2 and dic["FDTRANSPOSED"]:
        data, axes = data.T, axes[::-1]
    names = ["FDF1", "FDF2"][-len(s.axes) :]
    for d, (own, name) in enumerate(zip(s.axes, names)):
        if own["domain"] == "time":
            axes[d] = {"width": dic[name + "SW"], "mhz": dic[name + "OBS"], "centre": dic[name + "CAR"]}
    return data, axes


# What the formats of nmrML files stand for, established with files whose original data exist. nmrglue cannot read most of them.
NMRML = {"complex128": "<f8", "float64": "<f8", "complex64int": "<i4", "integer32": "<i4", "class java.lang.integer": ">i4"}


def nmrml_peer(path: Path, s: Spectrum):
    """Decoded with regular expressions, without a library for XML or nmrML."""
    text = path.read_text(encoding="utf-8", errors="replace")
    tag, number = ("fidData", 0) if s.is_time() else ("spectrumDataArray", int(s.find["part"].split()[1]) - 1)
    head, body = re.findall(rf"<{tag}\b([^>]*)>([^<]*)</{tag}>", text)[number]
    fields = dict(re.findall(r'(\w+)="([^"]*)"', head))
    raw = base64.b64decode("".join(body.split()))
    raw = zlib.decompress(raw) if fields["compressed"].lower() == "true" else raw
    kind = NMRML[fields["byteFormat"].lower()]
    points = re.search(r'<DirectDimensionParameterSet\b[^>]*numberOfDataPoints="(\d+)"', text)
    if s.is_time() and kind == "<f8" and points and abs(len(raw) / 4 / int(points[1]) - 1) < 0.02:
        kind = "<f4"
    values = np.frombuffer(raw, kind).astype(float)
    if s.is_time():
        return values[0::2] + 1j * values[1::2], None
    axis = re.findall(r'<xAxis\b[^>]*startValue="([^"]*)" endValue="([^"]*)"', text)
    if axis:
        first, last = map(float, axis[number])
        return values, [first + (last - first) * np.arange(values.size) / values.size]
    return values[1::2], [values[0::2]]


# --- comparisons --------------------------------------------------------------------------------------------------------


def compare_values(own: np.ndarray, peer: np.ndarray) -> tuple[bool, str]:
    if peer.ndim != own.ndim:
        peer = peer.squeeze()
    if not np.iscomplexobj(peer):
        own = own.real
    note = ""
    if own.shape != peer.shape:
        # nmrglue keeps the filling at the end of rows and rows without data.
        if own.ndim != peer.ndim or any(a > b for a, b in zip(own.shape, peer.shape)):
            return False, f"shape {own.shape} against {peer.shape}"
        cut = tuple(slice(0, n) for n in own.shape)
        beyond = np.count_nonzero(peer) - np.count_nonzero(peer[cut])
        note = f", {peer.shape} there, {beyond} values beyond"
        if beyond:
            return False, f"shape {own.shape}{note}"
        peer = peer[cut]
    worst = float(np.max(np.abs(own - peer)) / (np.max(np.abs(peer)) or 1.0))
    each = np.abs(own - peer) <= VALUES * np.maximum(np.abs(peer), 1e-300)
    return bool(each.all()), f"{own.size} values, largest difference {worst:.1e}{note}"


def compare_signs(s: Spectrum, peer: np.ndarray) -> tuple[bool, str]:
    """Like `compare_values`, but allows what brings the signs of a format into the common form, and names it."""
    peer = peer if np.iscomplexobj(s.data) or not np.iscomplexobj(peer) else peer.real
    if s.data.ndim == 2 and peer.ndim == 2 and peer.shape[0] > s.data.shape[0]:
        peer = peer[: s.data.shape[0]]
    if s.data.ndim == 1 and peer.ndim == 2 and peer.shape[0] == 1:
        peer = peer[0]

    def negated(z):
        z = z.copy()
        z[1::2] *= -1
        return z

    changes = {"unchanged": lambda z: z, "imaginary part negated": np.conj}
    if peer.ndim == 2 and len(peer) % 2 == 0:
        for name, change in list(changes.items()):
            changes[f"{name}, every second row negated"] = lambda z, c=change: negated(c(z))
            changes[f"{name}, rows of each pair exchanged"] = lambda z, c=change: c(z).reshape(-1, 2, z.shape[1])[:, ::-1].reshape(z.shape)
    results = [(*compare_values(s.data, change(peer)), name) for name, change in changes.items()]
    ok, text, name = next((r for r in results if r[0]), results[0])
    return ok, f"{text} ({name})"


def compare_parameters(s: Spectrum, axes: list) -> tuple[bool | None, str]:
    """Width and position of time axes: both ends of the spectrum they will give, in points."""
    worst = None
    for own, peer in zip(s.axes, axes):
        if not isinstance(peer, dict) or own["centre_ppm"] is None or None in peer.values():
            continue
        point = peer["width"] / peer["mhz"] / own["size"]
        for side in (-0.5, 0.5):
            a = own["centre_ppm"] + side * own["width_hz"] / own["reference_mhz"]
            b = peer["centre"] + side * peer["width"] / peer["mhz"]
            worst = max(worst or 0.0, abs(a - b) / point)
    if worst is None:
        return None, "no independent reference"
    return worst <= POSITION, f"largest difference {worst:.3f} points"


def compare_axes(s: Spectrum, axes: list[np.ndarray]) -> tuple[bool, str]:
    """Half a point at both ends and at the strongest signals of the spectrum."""
    worst = 0.0
    for d, (own, peer) in enumerate(zip(s.axes, axes)):
        if own["unit"] != "ppm":
            continue
        n = own["size"]
        if len(peer) != n:
            return False, f"axis {d}: {n} points against {len(peer)}"
        profile = np.abs(s.data) if s.data.ndim == 1 else np.abs(s.data).max(axis=1 - d)
        for i in [0, n - 1, *strongest(profile, 5)]:
            worst = max(worst, abs(place(own, float(i)) - peer[int(i)]) / abs(own["step"]))
    return worst <= POSITION, f"largest difference {worst:.3f} points"


def strongest(m: np.ndarray, count: int) -> list[int]:
    """Separate maxima of a curve, strongest first."""
    m = m.copy()
    found = []
    for _ in range(count):
        i = int(np.argmax(m))
        found.append(i)
        m[max(0, i - m.size // 60) : i + m.size // 60 + 1] = 0
    return found


def transform_direct(z: np.ndarray, axis: dict, size: int) -> tuple[np.ndarray, np.ndarray]:
    """Spectrum along the direct dimension and the distance of its points from the centre in units of the width."""
    n = z.shape[-1]
    window = np.cos(np.linspace(0, np.pi / 2, n))
    if np.iscomplexobj(z):
        f = np.fft.fftshift(np.fft.fftfreq(size))
        s = np.fft.fftshift(np.fft.fft(z * window, size, axis=-1), axes=-1)
        return s * np.exp(2j * np.pi * f * (axis["group_delay"] or 0.0)), f
    # Sequential quadrature: see `Block` in crates/spectro-io/src/data.rs.
    signs = np.where(np.arange(n) % 4 < 2, 1.0, -1.0)
    s = np.fft.fft(z * signs * window, 2 * size, axis=-1)[..., :size]
    return np.conj(s), 0.5 - np.arange(size) / size


def fill_grid(s: np.ndarray, sampling: dict, rounds: int = 60) -> np.ndarray:
    """Estimates increments that were not recorded: keep what stands out of the spectrum, step by step (soft threshold)."""
    n = sampling["grid"]
    recorded = np.array(sampling["positions"])
    measured = np.zeros((n, s.shape[1]), complex)
    measured[recorded] = s
    found = np.zeros_like(measured)
    level = np.abs(np.fft.fft(measured, axis=0)).max(axis=0) * 0.98
    for _ in range(rounds):
        rest = np.zeros_like(measured)
        rest[recorded] = measured[recorded] - np.fft.ifft(found, axis=0)[recorded]
        found = found + np.fft.fft(rest, axis=0)
        size = np.abs(found)
        found = found * np.maximum(1 - level / np.maximum(size, 1e-300), 0)
        level = level * 0.93
    full = np.fft.ifft(found, axis=0)
    full[recorded] = measured[recorded]
    return full


def transform_indirect(s: np.ndarray, axis: dict, size: int) -> tuple[np.ndarray, np.ndarray]:
    encoding = axis["encoding"]
    sense = 1.0
    if encoding in ("states", "states_tppi"):
        s = s[0::2] + 1j * s[1::2]
    elif encoding == "echo_antiecho":
        s = s[1::2]
    elif encoding == "qf":
        sense = -1.0
    if axis["sampling"]:
        s = fill_grid(s, axis["sampling"])
    n = s.shape[0]
    if encoding == "states_tppi":
        s = s * ((-1.0) ** np.arange(n))[:, None]
    s = s * np.cos(np.linspace(0, np.pi / 2, n))[:, None]
    if encoding == "tppi":
        return np.abs(np.fft.fft(s, 2 * size, axis=0))[:size], 0.5 - np.arange(size) / size
    f = np.fft.fftshift(np.fft.fftfreq(size))
    return np.abs(np.fft.fftshift(np.fft.fft(s, size, axis=0), axes=0)), sense * f


def shifts(axis: dict, distance: np.ndarray) -> np.ndarray:
    return axis["centre_ppm"] + distance * axis["width_hz"] / axis["reference_mhz"]


def resample(m: np.ndarray, x: np.ndarray, target: np.ndarray) -> np.ndarray:
    """Values at other places of the last axis, zero outside."""
    order = np.argsort(x)
    return np.stack([np.interp(target, x[order], row[order], left=0, right=0) for row in np.atleast_2d(m)])


def displacement(a: np.ndarray, b: np.ndarray) -> tuple[tuple[int, ...], float]:
    """By how many points `a` has to be moved to lie best on `b`, and how well it fits then (1 is perfect)."""
    # The root keeps a single huge signal from deciding alone.
    a, b = (np.sqrt(np.abs(v)) for v in (a, b))
    a, b = a - np.median(a), b - np.median(b)
    c = np.fft.irfftn(np.conj(np.fft.rfftn(a)) * np.fft.rfftn(b), a.shape)
    at = np.unravel_index(int(np.argmax(c)), c.shape)
    lags = tuple(int(i) if i <= n // 2 else int(i) - n for i, n in zip(at, c.shape))
    return lags, float(c[at] / np.sqrt((a * a).sum() * (b * b).sum()))


def compare_raw(raw: Spectrum, processed: Spectrum) -> tuple[bool | None, str] | None:
    """Does our own transform, displayed on the vendor's axes, lie on the vendor's spectrum?"""
    axes = [*raw.axes, *processed.axes]
    if any(a["unit"] not in ("ppm", "seconds") for a in axes) or any(a["centre_ppm"] is None for a in axes):
        return None
    direct = raw.axes[-1]
    s, f = transform_direct(raw.data, direct, max(2 * direct["size"], 1024))
    target = [place(a, np.arange(a["size"])) for a in processed.axes]
    vendor = np.abs(processed.data)
    points = direct["size"] if np.iscomplexobj(raw.data) else direct["size"] / 2
    steps = [direct["width_hz"] / direct["reference_mhz"] / points / abs(processed.axes[-1]["step"])]
    if len(raw.axes) == 1:
        own = resample(np.abs(s), shifts(direct, f), target[0])[0]
        (lag,), fit = displacement(own, vendor)
        lags = [lag]
        # The control, as below.
        mirrored = displacement(resample(np.abs(s), shifts(direct, -f), target[0])[0], vendor)[1]
    else:
        indirect = raw.axes[0]
        if indirect["encoding"] is None:
            return None
        m, f1 = transform_indirect(s, indirect, 1024)
        m = resample(m, shifts(direct, f), target[1])
        own = resample(m.T, shifts(indirect, f1), target[0]).T
        lags, fit = displacement(own, vendor)
        # The control: with the indirect axis turned round it must fit worse.
        wrong = resample(m.T, shifts(indirect, -f1), target[0]).T
        mirrored = displacement(wrong, vendor)[1]
        pairs = indirect["encoding"] in ("states", "states_tppi", "echo_antiecho", "tppi")
        increments = indirect["sampling"]["grid"] if indirect["sampling"] else indirect["size"] / (2 if pairs else 1)
        steps.insert(0, indirect["width_hz"] / indirect["reference_mhz"] / increments / abs(processed.axes[0]["step"]))
    moved = [abs(l) / max(p, 1.0) for l, p in zip(lags, steps)]
    text = f"displaced by {' and '.join(f'{m:.2f}' for m in moved)} measured points, fit {fit:.2f}"
    if mirrored is not None:
        text += f" ({'indirect ' if len(raw.axes) > 1 else ''}axis mirrored: {mirrored:.2f})"
    if fit < 0.15 and mirrored < 0.15:
        return None, f"too little signal: {text}"
    if len(raw.axes) == 1 and abs(fit - mirrored) <= 0.02:
        return None, f"symmetric about its centre, which proves nothing about the direction: {text}"
    return max(moved) <= 1.0 and fit > mirrored + 0.02, text


def nuclei(s: Spectrum) -> list:
    return [a["nucleus"] for a in s.axes]


def partner(s: Spectrum, spectra: list[Spectrum], also_same_format: bool) -> Spectrum | None:
    """A processed spectrum of the same measurement in another file: same nuclei, and the most similar name."""
    best, length = None, 0
    for o in spectra:
        if o is s or o.error or o.is_time() or o.x is not None or nuclei(o) != nuclei(s):
            continue
        if o.find["format"] == s.find["format"] and not also_same_format:
            continue
        a, b = o.find["path"].lower(), s.find["path"].lower()
        same = len(os.path.commonprefix([a, b]))
        if same > length and same >= 0.8 * min(len(a), len(b)):
            best, length = o, same
    return best


def same_reference(raw: Spectrum, processed: Spectrum) -> tuple[Spectrum, str]:
    """Two files may put 0 ppm at different places. What counts here is the distance from the centre of the measurement."""
    note = ""
    moved = copy.deepcopy(processed)
    for d, (a, b) in enumerate(zip(raw.axes, moved.axes)):
        if a["centre_ppm"] is None or b["centre_ppm"] is None or raw.find["path"] == processed.find["path"]:
            continue
        distance = a["centre_ppm"] - b["centre_ppm"]
        if abs(distance) > 1e-3:
            b["first"] += distance
            b["centre_ppm"] += distance
            note += f"; axis {d}: the references of the two files differ by {distance:+.3f} ppm"
    return moved, note


def compare_other_file(s: Spectrum, other: Spectrum) -> tuple[bool | None, str]:
    """The same processed spectrum in another format, read by another reader."""
    if any(a["unit"] != "ppm" for a in [*s.axes, *other.axes]):
        return None
    grid = [place(a, np.arange(a["size"])) for a in s.axes]
    source = [place(a, np.arange(a["size"])) for a in other.axes]
    m = np.abs(other.data.real)
    m = resample(m, source[-1], grid[-1])
    if len(grid) == 2:
        m = resample(m.T, source[0], grid[0]).T
    lags, fit = displacement(m.reshape(s.data.shape), np.abs(s.data.real))
    text = f"displaced by {' and '.join(map(str, lags))} points against {other.name}, fit {fit:.2f}"
    return max(map(abs, lags)) <= 1 and fit > 0.5, text


def compare_projections(s: Spectrum, spectra: list[Spectrum]):
    """Raw 2D data without a processed counterpart: do the signals lie where a 1D spectrum of the nucleus has some?

    A coarse judge for direction and place of the axes. The strongest signals of the 2D spectrum have to lie on lines of the
    1D spectrum far more often than on an axis turned round: within a measured point, or 10 Hz where that is more, because
    the maximum of a multiplet that is not resolved lies between the lines of the 1D spectrum."""
    if len(s.axes) != 2 or s.axes[0]["encoding"] is None or any(a["centre_ppm"] is None for a in s.axes):
        return
    m, f2 = transform_direct(s.data, s.axes[1], 4096)
    m, f1 = transform_indirect(m, s.axes[0], 1024)
    m = np.abs(m)
    # Ridges along the indirect dimension would hide everything else.
    m = np.clip(m - np.median(m, axis=0), 0, None)
    signals = []
    rest = m.copy()
    for _ in range(15):
        i, j = np.unravel_index(int(np.argmax(rest)), rest.shape)
        signals.append((i, j))
        rest[max(0, i - 16) : i + 17, max(0, j - 32) : j + 33] = 0
    if s.axes[0]["nucleus"] == s.axes[1]["nucleus"]:
        # Between equal nuclei most of the strongest signals form the diagonal; no other file is needed to judge that.
        x1, x2 = (shifts(a, f)[[signal[at] for signal in signals]] for at, (a, f) in enumerate(zip(s.axes, (f1, f2))))
        rows = s.axes[0]["size"] / (1 if s.axes[0]["encoding"] == "qf" else 2)
        near = max(s.axes[0]["width_hz"] / rows, 10.0) / s.axes[0]["reference_mhz"]
        on, off = (float(np.mean(np.abs(x - x2) <= near)) for x in (x1, 2 * s.axes[0]["centre_ppm"] - x1))
        yield "diagonal", on >= 0.6 and on > off + 0.3, f"{on:.0%} of the strongest signals, with the indirect axis turned round {off:.0%}"
    for name, axis, f, at in (("indirect", s.axes[0], f1, 0), ("direct", s.axes[1], f2, 1)):
        if at == 0 and s.axes[0]["nucleus"] == s.axes[1]["nucleus"]:
            continue
        plain = [o for o in spectra if not o.error and nuclei(o) == [axis["nucleus"]] and o.x is None]
        plain = [o for o in plain if o.axes[0]["centre_ppm"] is not None and o.find["experiment"]["kind"] in ("proton", "carbon")]
        if not plain:
            continue
        o = plain[0]
        if o.is_time():
            y, f1d = transform_direct(o.data, o.axes[0], 2 * o.data.size)
            y, x = np.abs(y), shifts(o.axes[0], f1d)
        else:
            y, x = np.abs(o.data), place(o.axes[0], np.arange(o.data.size))
        # The feet of strong lines raise the median far above the noise.
        lines = x[y > max(8 * np.median(y), y.max() * 0.004)]
        pairs = axis["encoding"] not in (None, "qf")
        increments = axis["sampling"]["grid"] if axis["sampling"] else axis["size"] / (2 if pairs else 1)
        near = max(axis["width_hz"] / increments, 10.0) / axis["reference_mhz"]
        own = shifts(axis, f)[[signal[at] for signal in signals]]
        turned = 2 * axis["centre_ppm"] - own

        def hits(places):
            return float(np.mean([np.min(np.abs(lines - p)) <= near for p in places]))

        text = f"{hits(own):.0%} of the strongest signals on a line of {o.name}, turned round {hits(turned):.0%}"
        yield f"{name} axis/1D", hits(own) >= 0.7 and hits(own) > hits(turned) + 0.2, text


def first_order_phase(root: Path, s: Spectrum) -> float | None:
    """PHC1 of the vendor's processing in degrees, from the parameters beside or in the file."""
    if s.find["format"] == "bruker":
        path = root / s.find["path"] / s.find["part"] / "procs"
    elif s.find["format"] == "jcamp_dx" and not s.find["part"]:
        path = (root if root.is_dir() else root.parent) / s.find["path"]
    else:
        return None
    found = re.search(rb"(?m)^##\$PHC1= *([-+.\deE]+)", path.read_bytes()) if path.is_file() else None
    return float(found.group(1)) if found else None


def compare_delay(root: Path, raw: Spectrum, processed: Spectrum) -> tuple[bool | None, str] | None:
    """A delay of d points turns the phase d times across the spectrum. What is left of it after the correction must be
    what the vendor's user corrected by hand (PHC1)."""
    axis, there = raw.axes[-1], processed.axes[-1]
    complex_1d = len(raw.axes) == 1 and np.iscomplexobj(raw.data) and np.iscomplexobj(processed.data)
    if not complex_1d or axis["group_delay"] is None or axis["centre_ppm"] is None or there["unit"] != "ppm":
        return None
    by_hand = first_order_phase(root, processed)
    if by_hand is None:
        return None
    s, f = transform_direct(raw.data, axis, 2 * max(axis["size"], processed.data.size))
    index = np.round((shifts(axis, f) - there["first"]) / there["step"]).astype(int)
    inside = (index >= 0) & (index < processed.data.size)
    f, s, vendor = f[inside], s[inside], processed.data[index[inside]]
    strong = np.abs(vendor) > 0.02 * np.sort(np.abs(vendor))[-3]
    candidates = np.arange(-80, 80, 0.05)
    turns = np.exp(2j * np.pi * np.outer(candidates, f[strong]))

    def best(other: np.ndarray) -> tuple[float, float]:
        product = (s * other)[strong]
        agreement = np.abs(turns @ product) / np.abs(product).sum()
        at = int(np.argmax(agreement))
        return float(candidates[at]), float(agreement[at])

    # The imaginary part of processed data has the opposite sign, see `Block`; so the product needs no conjugation. The
    # control has it: with a single line or two the phases can be made to agree in any case, and nothing is proven.
    (delay, agreement), (_, control) = best(vendor), best(np.conj(vendor))
    rest = delay - by_hand / 360
    text = f"{rest:+.2f} points beyond the vendor's own correction, phases agree to {agreement:.2f} (control: {control:.2f})"
    decisive = agreement > 0.8 and agreement > control + 0.2
    return (abs(rest) <= 0.25 if decisive else None), text


def compare_own_phases(raw: Spectrum) -> tuple[bool | None, str] | None:
    """The filter delay without a vendor's phase to compare with: after a correct delay the lines of a simple spectrum have
    the same phase everywhere. What is searched for is the delay that would still be needed to get there.

    Phases count twice their value, so that lines pointing down (DEPT) do not disturb."""
    if len(raw.axes) != 1 or not np.iscomplexobj(raw.data) or raw.axes[0]["unit"] != "seconds":
        return None
    n = raw.data.size
    size = 8 * n
    f = np.fft.fftshift(np.fft.fftfreq(size))
    delay = raw.axes[0]["group_delay"] or 0.0
    s = np.fft.fftshift(np.fft.fft(raw.data * np.exp(-4 * np.arange(n) / n), size)) * np.exp(2j * np.pi * f * delay)
    height = np.abs(s)
    rest = height.copy()
    floor = max(20 * np.median(rest), 0.03 * rest.max())
    lines = []
    while len(lines) < 14 and rest.max() > floor:
        i = int(np.argmax(rest))
        around = slice(max(0, i - size // 150), i + size // 150)
        rest[around] = 0
        # A broad background, as from fluorine in the probe, is no line: it lasts a few points only, and its phase tells
        # where the middle of these lies, not where the signal begins.
        if height[i] > 4 * np.median(height[around]):
            lines.append(i)
    if len(lines) < 5 or np.ptp(f[lines]) < 0.25:
        return None, "too few lines or too close together to judge the delay"
    candidates = np.arange(-6, 6.001, 0.02)
    turns = np.exp(2j * (np.angle(s[lines]) + 2 * np.pi * np.outer(candidates, f[lines])))
    weights = np.abs(s[lines])
    agreement = np.abs(turns @ weights) / weights.sum()
    at, now = int(np.argmax(agreement)), float(agreement[np.argmin(np.abs(candidates))])
    text = (
        f"{len(lines)} lines, phases agree to {now:.2f} with the delay stated ({delay:.2f} points), "
        f"at best to {agreement[at]:.2f} with {candidates[at]:+.2f} points more"
    )
    if agreement[at] < 0.9:
        return None, f"{text}: phases differ for other reasons"
    # Near the best value the curve is flat; a rest counts only if it improves the agreement.
    return abs(candidates[at]) <= 0.5 or now > agreement[at] - 0.05, text


def compare_peaks(peaks: Spectrum, spectrum: Spectrum) -> tuple[bool | None, str]:
    """A list of peaks and the spectrum it was made from, both in one file."""
    axis = spectrum.axes[0]
    y = np.abs(spectrum.data)
    order = np.argsort(np.abs(peaks.data))[::-1][:10]
    differences = []
    for shift in peaks.x[order]:
        i = int(round((shift - axis["first"]) / axis["step"]))
        if not 2 < i < y.size - 3:
            return False, f"peak at {shift:.3f} lies outside of the spectrum"
        near = slice(max(0, i - 5), i + 6)
        differences.append(near.start + int(np.argmax(y[near])) - (shift - axis["first"]) / axis["step"])
    if len(differences) < 3:
        return None, "too few peaks for a judgement"
    # Fitted positions of overlapping lines need not lie on a maximum; an error of the axis would move all of them.
    typical = float(np.median(differences))
    return abs(typical) <= 1.0, f"{len(order)} strongest peaks, distance to the next maximum: median {typical:+.2f} points"


def compare_with_1d(two: Spectrum, spectra: list[Spectrum]):
    """Every signal of a two-dimensional spectrum has a line in the one-dimensional spectra of the sample."""
    if two.find["dimensions"] != 2 or two.is_time():
        return
    kinds = {"1H": "proton", "13C": "carbon"}
    allowed = {"1H": 0.1, "13C": 1.0}  # ppm; referencing and temperature differ a little between measurements
    for d, axis in enumerate(two.axes):
        nucleus = axis["nucleus"]
        ones = [
            o
            for o in spectra
            if not o.error and o.x is None and not o.is_time() and o.head["experiment"]["kind"] == kinds.get(nucleus)
        ]
        if axis["unit"] != "ppm" or not ones:
            continue
        one = np.abs(ones[0].data)
        lines = place(ones[0].axes[0], np.flatnonzero(one > max(8 * np.median(one), 0.01 * np.sort(one)[-3])))
        projection = np.abs(two.data).max(axis=1 - d)
        base = np.median(projection)
        peaks = [i for i in strongest(projection, 12) if projection[i] > max(4 * base, 0.08 * projection.max())]
        x = np.array([place(axis, i) for i in peaks])
        mirrored = 2 * place(axis, axis["size"] / 2) - x
        near = lambda at: sum(bool(np.any(np.abs(lines - v) <= allowed[nucleus])) for v in at)  # noqa: E731
        hits, control = near(x), near(mirrored)
        what = f"F{d + 1} against 1D {nucleus}"
        text = f"{hits} of {len(x)} signals have a line within {allowed[nucleus]} ppm (mirrored: {control})"
        # Noise along strong signals and lines too weak for the 1D spectrum cost some; a wrong axis costs most.
        if len(lines) and np.max(np.diff(np.sort(lines)), initial=0) <= allowed[nucleus]:
            extent = f"{lines.max():.1f} to {lines.min():.1f} ppm"
            yield what, None, f"the 1D spectrum shows nothing above its noise but one group of lines, {extent}"
            continue
        good = hits >= 0.7 * len(x) and hits > control
        bad = hits < 0.7 * len(x) and hits <= control
        yield what, None if len(x) < 2 or not (good or bad) else good, text


# --- main ---------------------------------------------------------------------------------------------------------------


def check_other_formats(root: Path, base: Path, s: Spectrum, spectra: list[Spectrum]):
    """Varian, JEOL, NMRPipe and nmrML."""
    kind = s.find["format"]
    peer = {"varian": varian_peer, "jeol": jeol_peer, "nmr_pipe": nmrpipe_peer, "nmr_ml": nmrml_peer}[kind]
    try:
        data, axes = peer((root if kind == "varian" else base / s.find["path"]), s)
    except Exception as problem:  # noqa: BLE001
        yield "values/peer", None, f"{type(problem).__name__}: {problem}"
        data, axes = None, None
    if isinstance(data, np.ndarray):
        yield "values/peer", *compare_signs(s, data)
    if axes and s.is_time():
        yield "axis/peer", *compare_parameters(s, axes)
    if s.is_time() and (result := compare_own_phases(s)):
        yield "delay", *result
    if axes and not s.is_time():
        yield "axis/peer", *compare_axes(s, axes)
    group = [o for o in spectra if o.find["group"] == s.find["group"] and not o.error and not o.is_time() and o is not s]
    other = next((o for o in group if nuclei(o) == nuclei(s)), None) or partner(s, spectra, also_same_format=s.is_time())
    if s.is_time():
        other, note = same_reference(s, other) if other else (None, "")
        result = compare_raw(s, other) if other else None
        if result:
            ok, text = result
            if ok is False and any("mirrored" in remark for remark in s.head["remarks"]):
                note += "; the file does not state the sense of rotation, and the reader says so"
                ok = None
            yield "own transform", ok, f"{text}, against {other.name}{note}"
        else:
            projections = list(compare_projections(s, spectra))
            yield from projections or [("own transform", None, "no processed spectrum to compare with")]
    elif other:
        # MestReNova files may be referenced anew. Only for JEOL: there the place of the axis was compared with nmrglue above.
        other, note = same_reference(s, other) if kind == "jeol" else (other, "")
        if result := compare_other_file(s, other):
            yield "other file", result[0], result[1] + note


def check(root: Path, spectra: list[Spectrum]):
    base = root if root.is_dir() else root.parent
    for s in spectra:
        # Records of assignments and files of other programs hold nothing to compare.
        if s.find["dimensions"] == 0:
            continue
        label = f"{s.find['format']} {s.find['domain']} {s.find['dimensions']}D"
        if s.error:
            yield s, label, "read", False, s.error["message"]
            continue
        if s.head["experiment"]["kind"] == "uv_vis":
            yield from ((s, label, *result) for result in compare_pairs(base / s.find["path"], s))
            continue
        if s.x is not None:
            group = [o for o in spectra if o.find["group"] == s.find["group"] and not o.error and o.x is None]
            result = compare_peaks(s, group[0]) if group else (None, "no spectrum to compare with")
            yield s, label, "list of peaks", *result
            continue
        kind = s.find["format"]
        if kind in ("varian", "jeol", "nmr_pipe", "nmr_ml"):
            yield from ((s, label, *result) for result in check_other_formats(root, base, s, spectra))
            continue
        if kind == "bruker":
            peer, ailsa = bruker_peer, bruker_ailsa
            where = root
        elif kind == "jcamp_dx":
            peer, ailsa = jcamp_peer, jcamp_ailsa
            where = base / s.find["path"]
        else:
            continue
        try:
            data, axes = peer(where, s)
        except Exception as problem:  # noqa: BLE001
            data, axes = f"nmrglue: {type(problem).__name__}: {problem}", None
        if isinstance(data, np.ndarray):
            # Where the file has the spectrum turned round, the reader changes signs or exchanges rows.
            turned = s.is_time() and any("REVERSE" in remark for remark in s.head["remarks"])
            yield s, label, "values/nmrglue", *(compare_signs(s, data) if turned else compare_values(s.data, data))
        else:
            yield s, label, "values/nmrglue", None, str(data)
        if axes:
            yield s, label, "axis/nmrglue", *compare_axes(s, axes)
        if kind == "jcamp_dx" and (result := compare_known(root.name, s)):
            yield s, label, "axis/usual shifts", *result
        if s.is_time():
            group = [o for o in spectra if o.find["group"] == s.find["group"] and not o.error and not o.is_time()]
            if not group:
                # Raw and processed data of one measurement in two files.
                same = ("kind", "date", "pulse_sequence", "title", "scans")
                alike = lambda o: all(o.head["experiment"][k] == s.head["experiment"][k] for k in same)  # noqa: E731
                group = [o for o in spectra if not o.error and not o.is_time() and alike(o)]
            group = [o for o in group if o.find["dimensions"] == s.find["dimensions"] and o.x is None]
            group = group or ([vendor] if kind == "jcamp_dx" and (vendor := spinsolve_spectrum(root)) else [])
            result = compare_raw(s, group[0]) if group else None
            yield s, label, "own transform", *(result or (None, "no vendor's spectrum to compare with"))
            result = compare_delay(root, s, group[0]) if group and isinstance(group[0], Spectrum) else None
            if result:
                yield s, label, "filter delay", *result
            continue
        for result in compare_with_1d(s, spectra):
            yield s, label, *result
        other = ailsa(where, s)
        if isinstance(other, str):
            yield s, label, "ailsa", None, other
        elif other:
            yield s, label, "values/ailsa", *compare_values(s.data.real, np.asarray(other[0]))
            yield s, label, "axis/ailsa", *compare_axes(s, other[1])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("sources", nargs="+", type=Path)
    parser.add_argument("--dump", default="target/release/examples/dump")
    parser.add_argument("--json", type=Path)
    parser.add_argument("--failures-only", action="store_true")
    options = parser.parse_args()
    results = []
    for source in options.sources:
        for s, label, what, ok, text in check(source, read_all(options.dump, source)):
            word = {True: "ok", False: "FAILED", None: "not compared"}[None if ok is None else bool(ok)]
            results.append({"source": source.name, "find": s.name, "kind": label, "check": what, "result": word, "detail": text})
            if not options.failures_only or word == "FAILED":
                print(f"{word:12} {source.name} | {s.name} | {label} | {what}: {text}")
    if options.json:
        options.json.write_text(json.dumps(results, indent=1))
    counts = {w: sum(r["result"] == w for r in results) for w in ("ok", "FAILED", "not compared")}
    print(", ".join(f"{n} {w}" for w, n in counts.items()))
    return 1 if counts["FAILED"] else 0


if __name__ == "__main__":
    sys.exit(main())
