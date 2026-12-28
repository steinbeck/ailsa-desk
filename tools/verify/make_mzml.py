#!/usr/bin/env python3
"""Write small mzML files with made-up spectra in every encoding the reader supports.

    python tools/verify/make_mzml.py <output folder>

Needs psims, numpy and pynumpress. The files in crates/spectro-io/tests/data/mzml/made-up-*/ come
from here.
"""
import base64
import re
import sys
import zlib
from pathlib import Path

import numpy as np
from psims.mzml.writer import IndexedMzMLWriter, MzMLWriter

LINEAR, POSITIVE, SLOF = (f"MS-Numpress {kind} compression" for kind in ("linear prediction", "positive integer", "short logged float"))

ENCODINGS = {
    "plain": (np.float64, np.float32, ("none", "none"), MzMLWriter),
    "zlib-indexed": (np.float64, np.float64, ("zlib", "zlib"), IndexedMzMLWriter),
    "numpress": (np.float64, np.float64, (LINEAR, SLOF), MzMLWriter),
    "numpress-zlib": (np.float64, np.float64, (LINEAR, POSITIVE), MzMLWriter),
}


def spectra():
    """Caffeine, [M+H]+ with its isotopes, growing and fading, and one fragment spectrum in between."""
    pattern = [(195.0877, 1.0), (196.0907, 0.0982), (197.0930, 0.0085)]
    noise = np.random.default_rng(1)
    for i, height in enumerate([0.1, 0.6, 1.0, 0.7, 0.2]):
        mz = np.concatenate([np.sort(noise.uniform(50, 190, 12)), [m for m, _ in pattern], np.sort(noise.uniform(200, 400, 9))])
        intensity = np.concatenate([noise.uniform(50, 500, 12), [h * height * 1e6 for _, h in pattern], noise.uniform(50, 500, 9)])
        yield 1, 0.5 + 0.02 * i, np.round(mz, 4), np.round(intensity), None
        if i == 2:
            yield 2, 0.55, np.array([110.0713, 138.0662, 195.0877]), np.array([2.1e4, 9.8e4, 1.2e4]), 195.0877


def write(path, mz_type, intensity_type, compression, writer):
    names = ["m/z array", "intensity array"]
    arrays, dtypes = dict(zip(names, compression)), dict(zip(names, (mz_type, intensity_type)))
    with writer(str(path), close=True) as out:
        out.controlled_vocabularies()
        out.file_description(["MS1 spectrum", "MSn spectrum"])
        out.software_list([{"id": "make", "version": "1", "params": ["custom unreleased software tool"]}])
        out.instrument_configuration_list([out.InstrumentConfiguration(id="IC1", component_list=[], params=["LTQ Orbitrap XL"])])
        out.data_processing_list([out.DataProcessing([out.ProcessingMethod(order=1, software_reference="make", params=["Conversion to mzML"])], id="DP")])
        with out.run(id="made_up", instrument_configuration="IC1", start_time="2026-01-01T00:00:00Z"):
            with out.spectrum_list(count=6):
                for n, (level, minutes, mz, intensity, precursor) in enumerate(spectra(), 1):
                    params = [{"ms level": level}, {"total ion current": float(intensity.sum())}, "positive scan" if level == 1 else "negative scan"]
                    if n != 2:
                        top = int(intensity.argmax())
                        params += [{"base peak m/z": float(mz[top])}, {"base peak intensity": float(intensity[top])}]
                    out.write_spectrum(
                        mz, intensity, id=f"controllerType=0 controllerNumber=1 scan={n * 10}", centroided=True, params=params, polarity=None,
                        scan_start_time=minutes, compression=arrays, encoding=dtypes,
                        precursor_information={"mz": precursor, "charge": 1, "intensity": 5e5, "activation": ["collision-induced dissociation"]} if precursor else None)


def pack_again(path):
    """psims cannot combine MS-Numpress with zlib, so this is done on the finished file."""
    text = path.read_text()
    for old, new in (("MS:1002312", "MS:1002746"), ("MS:1002313", "MS:1002747")):
        text = re.sub(rf'accession="{old}" name="([^"]*)"', rf'accession="{new}" name="\1 followed by zlib compression"', text)
    pack = lambda m: f"<binary>{base64.b64encode(zlib.compress(base64.b64decode(m[1]))).decode()}</binary>"
    path.write_text(re.sub(r"<binary>(.*?)</binary>", pack, text))


def main():
    for name, encoding in ENCODINGS.items():
        folder = Path(sys.argv[1], f"made-up-{name}")
        folder.mkdir(parents=True, exist_ok=True)
        write(folder / f"{name}.mzML", *encoding)
        if name == "numpress-zlib":
            pack_again(folder / f"{name}.mzML")


if __name__ == "__main__":
    main()
