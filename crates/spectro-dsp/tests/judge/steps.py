"""Checks each processing step against nmrglue and NumPy, number by number.

    python steps.py <arrays binary> <work folder> <1D experiment> <2D experiment> ...

Every step is isolated by a recipe that does nothing else; the inverse transform of the result shows what happened to the signal.
"""
import json
import subprocess
import sys

import nmrglue as ng
import numpy as np

from bruker import Bruker


def run(binary, case, recipe):
    json.dump(recipe, open(f"{case}/recipe.json", "w"))
    subprocess.run([binary, "process", case, f"{case}/recipe.json", f"{case}/out"], check=True, capture_output=True)
    shape = [a["size"] for a in json.load(open(f"{case}/out/meta.json"))["axes"]]
    re = np.fromfile(f"{case}/out/re.f64", "<f8").reshape(shape)
    try:
        im = np.fromfile(f"{case}/out/im.f64", "<f8").reshape(shape) if len(shape) == 1 else None
    except FileNotFoundError:
        im = None
    return re, im


def worst(name, a, b):
    """Largest deviation relative to the largest value."""
    d = np.abs(np.asarray(a) - np.asarray(b)).max() / np.abs(b).max()
    print(f"| {name} | {d:.1e} | {'ok' if d < 1e-6 else 'DIFFERENT'} |")
    return d < 1e-6


def descending(z):
    """Output of an FFT with the highest frequency first."""
    n = z.shape[-1]
    return z[..., (n // 2 - np.arange(n)) % n]


def signal(re, im):
    """Signal behind a 1D result (the imaginary part has the sign of Bruker's 1i)."""
    s = re - 1j * im
    n = s.size
    return np.fft.ifft(s[(n // 2 - np.arange(n)) % n])


def one(binary, work, folder):
    b = Bruker(folder)
    z = b.raw[::2] + 1j * b.raw[1::2]
    read = ng.bruker.read(folder, read_pulseprogram=False)[1]
    ok = worst("raw values, 1D, against nmrglue", z[: read.size], read)
    case = f"{work}/steps"
    b.export(case)
    meta = json.load(open(f"{case}/meta.json"))
    delay = meta["axes"][0]["group_delay"]
    meta["axes"][0]["group_delay"] = None
    json.dump(meta, open(f"{case}/meta.json", "w"))
    n, size = z.size, 1 << int(np.ceil(np.log2(z.size)) + 1)
    plain = dict(size=size, first_point=1.0)

    def spectrum(**more):
        return run(binary, case, dict(dims=[plain | more]))

    zf = ng.proc_base.zf_size(z, size)
    ok &= worst("zero filling and transform", signal(*spectrum()), zf)
    ok &= worst("transform against numpy.fft", spectrum()[0], descending(np.fft.fft(zf)).real)
    # nmrglue counts line broadening per point and ends its bells one point earlier
    ok &= worst("exponential 2 Hz", signal(*spectrum(window=dict(shape="exponential", hz=2.0)))[:n], ng.proc_base.em(z, lb=2.0 / b.width))
    t = np.arange(n) / b.width
    lb, gb, aq = -3.0, 0.2, n / b.width
    # gm: exp(e - g²) with e = pi (n/sw) g1, g = 0.6 pi (n/sw) g2 - ...; written out here with the terms of Bruker's manual
    gauss = np.exp(-np.pi * lb * t + np.pi * lb * t**2 / (2 * gb * aq))
    ok &= worst("Lorentz-to-Gauss -3 Hz, 0.2", signal(*spectrum(window=dict(shape="gaussian", lb=lb, gb=gb)))[:n], z * gauss)
    bell = ng.proc_base.sp(np.append(z, 0), off=0.0, end=1.0, pow=1)[:n]
    ok &= worst("sine bell", signal(*spectrum(window=dict(shape="sine", ssb=0)))[:n], bell)
    bell = ng.proc_base.sp(np.append(z, 0), off=0.5, end=1.0, pow=2)[:n]
    ok &= worst("squared sine bell, SSB 2", signal(*spectrum(window=dict(shape="sine_squared", ssb=2)))[:n], bell)
    bell = ng.proc_base.sp(np.append(z, 0), off=0.25, end=1.0, pow=2)[:n]
    ok &= worst("squared sine bell, SSB 4", signal(*spectrum(window=dict(shape="sine_squared", ssb=4)))[:n], bell)
    half = z.copy()
    half[0] *= 0.5
    ok &= worst("first point halved", signal(*spectrum(first_point=0.5))[:n], half)
    re, im = spectrum(phase0=33.0, phase1=-120.0)
    # the last point of nmrglue's axis lies one step before the full first-order phase, as here
    turned = ng.proc_base.ps(descending(np.fft.fft(zf)), p0=-33.0, p1=120.0)
    ok &= worst("phase 33, -120", re - 1j * im, turned)
    if delay:
        meta["axes"][0]["group_delay"] = delay
        json.dump(meta, open(f"{case}/meta.json", "w"))
        re, im = run(binary, case, dict(dims=[plain]))
        shift = np.exp(-2j * np.pi * delay * np.arange(size) / size)
        ok &= worst(f"filter delay {delay:.3f}", re - 1j * im, descending(np.fft.fft(zf)) * shift)
    return ok


def two(binary, work, folder):
    """The whole 2D chain with other means: complex arithmetic on full matrices instead of columns."""
    b = Bruker(folder)
    case = f"{work}/steps2"
    b.export(case)
    n1, n2 = 512, 1024
    p2, p1 = (40.0, 25.0), (90.0, -180.0)
    recipe = dict(dims=[dict(window=dict(shape="sine_squared", ssb=2), size=n1, phase0=p1[0], phase1=p1[1], first_point=0.7),
                        dict(window=dict(shape="none"), size=n2, phase0=p2[0], phase1=p2[1])])

    def phase(p, n):
        return np.exp(-1j * np.deg2rad(p[0] + p[1] * np.arange(n) / n))

    def half_spectrum(x, n):
        """Real samples at twice the rate."""
        return np.fft.fft(x, 2 * n)[..., :n].conj()

    if b.sequential:
        k = np.arange(b.raw.shape[1])
        s = b.raw * np.where(k % 4 < 2, 1, -1)
        s[:, 0] *= 0.5
        s = half_spectrum(s, n2)
    else:
        z = b.raw[:, ::2] + 1j * b.raw[:, 1::2]
        if not b.delay:
            z[:, 0] *= 0.5
        s = descending(np.fft.fft(z[:, :n2], n2)) * np.exp(-2j * np.pi * b.delay * np.arange(n2) / n2)
    s = s * phase(p2, n2)
    pairs = b.mode in ("states", "states_tppi", "echo_antiecho")
    m = s.shape[0] // 2 if pairs else s.shape[0]
    w = np.sin(np.pi / 2 * np.arange(m) / m + np.pi / 2) ** 2
    w[0] *= 0.7
    if pairs:
        a, c = s[0 : 2 * m : 2], s[1 : 2 * m : 2]
        if b.mode == "echo_antiecho":
            a, c = 1j * (a + c), c - a
        if b.mode == "states_tppi":
            sign = (-1.0) ** np.arange(m)[:, None]
            a, c = a * sign, c * sign
        r = descending(np.fft.fft(((a.real + 1j * c.real) * w[:, None]).T, n1)).T
    elif b.mode == "tppi":
        r = half_spectrum((s.real * w[:, None]).T, n1).T
    else:
        # downwards with the opposite direction is upwards
        r = np.fft.fftshift(np.fft.fft((s * w[:, None]).T, n1), axes=1).T
    r = r * phase(p1, n1)[:, None]
    return worst(f"2D {b.mode}{', sequential' if b.sequential else ''} ({b.pulse})", run(binary, case, recipe)[0], r.real)


print("| step | largest deviation | |\n|---|---|---|")
result = one(sys.argv[1], sys.argv[2], sys.argv[3])
for f in sys.argv[4:]:
    result &= two(sys.argv[1], sys.argv[2], f)
sys.exit(0 if result else 1)
