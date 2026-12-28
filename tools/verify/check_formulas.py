#!/usr/bin/env python3
"""Compare the formula search with an independent brute-force enumeration, and the isotope patterns with molmass.

    python tools/verify/check_formulas.py <path of the example program `formulas`>

Needs numpy and molmass. The atomic masses come from molmass, not from the program under test.
"""
import subprocess
import sys

import numpy as np
from molmass import ELEMENTS, Formula

ELECTRON = 0.000548579909065
# ion: molecules, atoms gained (+) or lost (-), charge, charge of the molecule itself
IONS = {
    "[M+H]+": (1, {"H": 1}, 1, 0),
    "[M+Na]+": (1, {"Na": 1}, 1, 0),
    "[M+NH4]+": (1, {"N": 1, "H": 4}, 1, 0),
    "[M+K]+": (1, {"K": 1}, 1, 0),
    "[M]+•": (1, {}, 1, 0),
    "[M]+": (1, {}, 1, 1),
    "[M+2H]2+": (1, {"H": 2}, 2, 0),
    "[M+H-H2O]+": (1, {"H": -1, "O": -1}, 1, 0),
    "[2M+Na]+": (2, {"Na": 1}, 1, 0),
    "[M-H]-": (1, {"H": -1}, -1, 0),
    "[M+Cl]-": (1, {"Cl": 1}, -1, 0),
    "[M+HCOO]-": (1, {"C": 1, "H": 1, "O": 2}, -1, 0),
}
VALENCE = {"H": 1, "B": 3, "C": 4, "N": 3, "O": 2, "F": 1, "Si": 4, "P": 3, "S": 2, "Cl": 1, "Br": 1, "I": 1}
NINE = "C,H,N,O,P,S,F,Cl,Br"
FEW = "C:1-,H,N:0-10,O,S:0-2,Cl:0-3,Br:0-2"
QUESTIONS = [
    # m/z, ion, ppm, elements
    (195.0877, "[M+H]+", 5, NINE),  # caffeine
    (217.0696, "[M+Na]+", 5, NINE),
    (194.0798, "[M]+•", 10, NINE),
    (179.0561, "[M-H]-", 5, NINE),  # glucose
    (104.1070, "[M]+", 10, NINE),  # choline
    (166.0863, "[M+H]+", 5, NINE),  # ephedrine without water, phenylalanine
    (181.0506, "[M+H]+", 5, NINE),  # acetylsalicylic acid
    (219.1380, "[M+H]+", 3, NINE),  # C14H18O2
    (241.1199, "[M+Na]+", 3, NINE),
    (296.0245, "[M+H]+", 5, NINE),
    (324.1040, "[M+H]+", 5, NINE),
    (255.0652, "[M+H]+", 5, NINE),
    (321.0040, "[M-H]-", 5, NINE),  # chloramphenicol
    (387.1067, "[M+HCOO]-", 5, FEW),
    (377.0856, "[M+Cl]-", 5, FEW),  # sucrose
    (360.1500, "[M+NH4]+", 5, FEW),
    (163.0601, "[M+H-H2O]+", 10, NINE),
    (411.1500, "[2M+Na]+", 5, FEW),
    (500.2000, "[M+H]+", 5, NINE),  # the speed requirement
    (499.9000, "[M+H]+", 5, NINE),
    (609.2807, "[M+H]+", 5, FEW),  # reserpine
    (408.2000, "[M+2H]2+", 3, FEW),
    (854.3000, "[M+H]+", 2, "C:1-,H,N:0-6,O"),
    (233.0435, "[M+K]+", 5, NINE),
    (150.0000, "[M+H]+", 200, "C:0-,H,B:0-3,Si:0-3,I:0-1,O,N"),
]


def mass(element):
    return max(ELEMENTS[element].isotopes.values(), key=lambda i: i.abundance).mass


def bounds(text):
    out = {}
    for part in text.split(","):
        element, _, span = part.partition(":")
        low, _, high = (span or "0-").partition("-")
        out[element] = (int(low), int(high) if high else None)
    return out


def enumerate_all(mz, ion, ppm, elements):
    """Every combination of the heteroatoms, then every number of carbons; hydrogen follows from the rest."""
    molecules, change, charge, own = IONS[ion]
    spans = bounds(elements)
    extra = sum(n * mass(e) for e, n in change.items()) - charge * ELECTRON
    target = (mz * abs(charge) - extra) / molecules
    window = mz * abs(charge) * ppm * 1e-6 / molecules * 1.01 + 1e-6
    names = [e for e in spans if e != "H"]
    total = np.zeros(1)
    counts = np.zeros((1, 0), dtype=np.int32)
    for e in names:
        low, high = spans[e]
        most = int((target + window) / mass(e)) if high is None else high
        pieces_t, pieces_c = [], []
        for n in range(low, most + 1):
            ok = total + n * mass(e) <= target + window
            if not ok.any():
                break
            pieces_t.append(total[ok] + n * mass(e))
            pieces_c.append(np.hstack([counts[ok], np.full((ok.sum(), 1), n, dtype=np.int32)]))
        if not pieces_t:
            return set(), 0
        total, counts = np.concatenate(pieces_t), np.vstack(pieces_c)
    low, high = spans["H"]
    hydrogens = np.rint((target - total) / mass("H")).astype(np.int64)
    good = (hydrogens >= low) & (hydrogens <= (high if high is not None else 10**6))
    total, counts, hydrogens = total[good], counts[good], hydrogens[good]
    calculated = (molecules * (total + hydrogens * mass("H")) + extra) / abs(charge)
    good = np.abs((mz - calculated) / calculated * 1e6) <= ppm
    counts, hydrogens = counts[good], hydrogens[good]
    found, impossible = set(), 0
    for row, h in zip(counts, hydrogens):
        atoms = {e: int(n) for e, n in zip(names, row) if n} | ({"H": int(h)} if h else {})
        if any(molecules * atoms.get(e, 0) + n < 0 for e, n in change.items()):
            continue
        twice = 2 + own + sum((VALENCE[e] - 2) * n for e, n in atoms.items())
        if twice < 0 or twice % 2:
            impossible += 1
        else:
            found.add(tuple(sorted(atoms.items())))
    return found, impossible


def parse(formula):
    return tuple(sorted((e, n) for e, n, *_ in ((i.symbol, i.count) for i in Formula(formula).composition().values())))


def pattern(formula, ion):
    molecules, change, charge, _ = IONS[ion]
    atoms = {e: n * molecules for e, n in parse(formula)}
    for e, n in change.items():
        atoms[e] = atoms.get(e, 0) + n
    text = "".join(f"{e}{n}" for e, n in atoms.items() if n)
    spectrum = Formula(text).spectrum(min_intensity=1e-4)
    light = sum(max(ELEMENTS[e].isotopes.values(), key=lambda i: i.abundance).massnumber * n for e, n in atoms.items())
    base = spectrum[light].fraction
    return {a - light: ((s.mass - charge * ELECTRON) / abs(charge), s.fraction / base) for a, s in spectrum.items()}


def main():
    questions = [f"{mz} {ion} {ppm} {elements}" for mz, ion, ppm, elements in QUESTIONS]
    done = subprocess.run([sys.argv[1]], input="\n".join(questions), capture_output=True, text=True, check=True)
    blocks = done.stdout.split("# ")[1:]
    failures = 0
    for question, block in zip(QUESTIONS, blocks, strict=True):
        head, *lines = block.strip().split("\n")
        *_, total, impossible, complete, ms = head.split()
        got = {}
        for line in lines:
            formula, mz, ppm, dbe, *peaks = line.split()
            got[parse(formula)] = (formula, float(mz), peaks)
        want, want_impossible = enumerate_all(*question)
        same = set(got) == want and int(total) == len(want) and int(impossible) == want_impossible and complete == "true"
        worst_mz = worst_height = 0.0
        for formula, _, peaks in list(got.values())[:40]:
            reference = pattern(formula, question[1])
            for peak in peaks:
                offset, mz, height = peak.split(":")
                ref_mz, ref_height = reference[int(offset)]
                worst_mz = max(worst_mz, abs(float(mz) - ref_mz))
                worst_height = max(worst_height, abs(float(height) - ref_height) / max(ref_height, 1e-2))
        same &= worst_mz < 2e-4 and worst_height < 0.02
        failures += not same
        print(f"{'ok  ' if same else 'FAIL'} {question[0]:9.4f} {question[1]:11} {question[2]:>3} ppm: {len(got):5} formulas, "
              f"{want_impossible:6} impossible, {float(ms):6.1f} ms, isotopes within {worst_mz:.1e} u and {worst_height:.1%}")
        if set(got) != want:
            print("     only here:", sorted(set(got) - want)[:5], "only there:", sorted(want - set(got))[:5])
    print(f"{len(QUESTIONS) - failures} of {len(QUESTIONS)} agree")
    sys.exit(failures > 0)


if __name__ == "__main__":
    main()
