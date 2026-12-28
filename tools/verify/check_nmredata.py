#!/usr/bin/env python3
"""Compare the NMReDATA reader and writer with RDKit and with a small independent parser of the tags.

    python tools/verify/check_nmredata.py <path of the example program `nmredata`> <SD files or folders ...>

RDKit judges the structure (elements, positions, bonds, hydrogens) of every record and has to read every file written.
The parser below knows only the plain cases of the format; what it cannot read is counted, not guessed.
"""
import json
import re
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

from rdkit import Chem, RDLogger

RDLogger.DisableLog("rdApp.*")
NUMBER = r"-?\d+\.?\d*(?:[eE][-+]?\d+)?"


def molecule(text):
    # RDKit insists on the columns of the counts line, which some files miss by one.
    counts = re.search(r"^ *(\d+) +(\d+) .*V2000$", text, re.M)
    fixed = text.replace(counts[0], f"{int(counts[1]):3}{int(counts[2]):3}  0  0  0  0  0  0  0  0999 V2000", 1)
    for variant in (text, fixed):
        supplier = Chem.SDMolSupplier()
        supplier.SetData(variant, sanitize=False, removeHs=False)
        mols = [m for m in supplier if m is not None]
        if mols:
            return mols[0]
    return None


def tags(text):
    """Tag name to list of lines, comments removed. Repeated names get a number, as the format demands."""
    out = {}
    text = text.split("$$$$")[0]
    for name, body in re.findall(r"^>[^<\n]*<NMREDATA_([^>]+)>[^\n]*\n(.*?)(?=^[ \t]*$|^>[^<\n]*<|\Z)", text, re.M | re.S):
        lines = body.rstrip("\n").split("\n")
        if sum(line.rstrip().endswith("\\") for line in lines) * 2 > len(lines) and not re.search(r"^\s*;", body, re.M):
            # Version 1.1: line ends mean nothing, a backslash ends the line.
            lines = "".join(line.rstrip() if line.rstrip().endswith("\\") else line for line in lines).split("\\")
        lines = [line.split(";")[0].strip().rstrip("\\").strip() for line in lines]
        plain, n = name.split("#")[0], 1
        while name in out:
            n += 1
            name = f"{plain}#{n}"
        out[name] = [line for line in lines if line]
    return out


def readable(mol):
    try:
        return Chem.SanitizeMol(Chem.Mol(mol), catchErrors=True) == Chem.SanitizeFlags.SANITIZE_NONE
    except Exception:
        return False


def compare_structure(mol, structure, problems):
    atoms = structure["atoms"]
    if mol.GetNumAtoms() != len(atoms):
        problems.append(f"{len(atoms)} atoms, RDKit {mol.GetNumAtoms()}")
        return
    mol.UpdatePropertyCache(strict=False)
    where = mol.GetConformer().GetPositions() if mol.GetNumConformers() else None
    for atom, ours in zip(mol.GetAtoms(), atoms, strict=True):
        i = atom.GetIdx()
        if atom.GetSymbol() != ours["element"] or atom.GetFormalCharge() != ours["charge"]:
            problems.append(f"atom {i + 1} is {ours['element']}{ours['charge']:+}, RDKit {atom.GetSymbol()}")
        # Coordinates of five digits do not fit their columns; RDKit then reads something else.
        wide = max(map(abs, ours["position"])) >= 1e4
        if where is not None and not wide and max(abs(a - b) for a, b in zip(where[i], ours["position"], strict=True)) > 1e-6:
            problems.append(f"atom {i + 1} lies elsewhere")
        if atom.GetTotalNumHs() != ours["hydrogens"]:
            problems.append(f"atom {i + 1} ({ours['element']}) has {ours['hydrogens']} H, RDKit {atom.GetTotalNumHs()}")
    bonds = {(b.GetBeginAtomIdx(), b.GetEndAtomIdx(), b.GetBondTypeAsDouble()) for b in mol.GetBonds()}
    ours = {(b["a"], b["b"], {4: 1.5}.get(b["order"], float(b["order"]))) for b in structure["bonds"]}
    if bonds != ours:
        problems.append(f"bonds differ: {sorted(bonds ^ ours)[:4]}")


def compare_tags(lines, record, problems, skipped):
    """Every plain line of the file has to be in the record with the same values, and nothing else may be there."""
    want = []
    for line in lines.get("ASSIGNMENT", []) + lines.get("SIGNALS", []):
        m = re.fullmatch(rf"([^,]+?)\s*,\s*({NUMBER})((?:\s*,\s*H?\d+)*)", line)
        if m:
            label = re.sub(r'^<"(.*)">$', r"\1", m[1])
            want.append((label, None if float(m[2]) == 777.777 else float(m[2]), re.findall(r"H?\d+", m[3])))
        elif not re.match(r"Interchangeable|Equivalent", line):
            skipped["ASSIGNMENT"] += 1
    have = []
    hydrogens = [a["element"] == "H" for a in record["structure"]["atoms"]]
    for s in record["assignment"]:
        names = [f"H{a['hydrogens_of'] + 1}" if "hydrogens_of" in a else str(a["atom"] + 1) for a in s["atoms"]]
        have.append((s["label"], s["shift"], names))
    # Atoms that do not exist are left out by the reader with a remark; `H7` for a drawn hydrogen 7 means the atom.
    def plain(names):
        numbers = [(n, int(n.lstrip("H"))) for n in names]
        return [str(k) if hydrogens[k - 1] else n for n, k in numbers if 1 <= k <= len(hydrogens)]
    want = [(label, shift, plain(names)) for label, shift, names in want]
    merged = {}
    for label, shift, names in want:
        merged.setdefault((label, shift), []).extend(n for n in names if n not in merged.get((label, shift), []))
    want = [(label, shift, names) for (label, shift), names in merged.items()]
    if want != have:
        problems.append(f"assignment differs: {[p for p in zip(want, have) if p[0] != p[1]][:2]} {len(want)} {len(have)}")

    want = []
    for line in lines.get("J", []):
        m = re.fullmatch(rf"([^,]+?)\s*,\s*([^,]+?)\s*,\s*({NUMBER})(?:\s*,\s*nb=(\d+))?", line)
        if m:
            want.append((*(re.sub(r'^<"(.*)">$', r"\1", x) for x in m.group(1, 2)), float(m[3]), m[4] and int(m[4])))
        else:
            skipped["J"] += 1
    if want != [(c["a"], c["b"], c["value"], c["bonds"]) for c in record["couplings"]]:
        problems.append("couplings differ")

    spectra = {}
    for s in record["spectra"]:
        name = f"{s['dimensions']}D_{'_'.join([s['nuclei'][0], *s['mixing'], *s['nuclei'][1:]])}" if s["nuclei"] else "?"
        n = sum(k.split("#")[0] == name for k in spectra) + 1
        spectra[name if n == 1 else f"{name}#{n}"] = s
    for tag, body in lines.items():
        if not re.match(r"\dD_", tag):
            continue
        ours = spectra.get(tag)
        if ours is None:
            skipped[f"tag {tag.split('#')[0]}"] += 1
            continue
        larmor = [float(re.match(NUMBER, v)[0]) for v in re.findall(r"^Larmor=(.*)", "\n".join(body), re.M)]
        if larmor and larmor[-1] != ours["larmor_mhz"]:
            problems.append(f"{tag}: frequency differs")
        body = [b for b in body if not re.match(r"[A-Za-z_0-9 ]+=", b)]
        two = tag.startswith("2D")
        signals = [b for b in body if (re.match(r"[^,]*/", b) if two else re.match(r"-?\d", b))]
        skipped[f"line of {tag[:2]}"] += len(body) - len(signals)
        if len(signals) != len(ours["signals"]):
            problems.append(f"{tag}: {len(ours['signals'])} signals, {len(signals)} lines")
            continue
        for line, s in zip(signals, ours["signals"], strict=True):
            compare_signal(tag, line, s, two, problems, skipped)


def compare_signal(tag, line, s, two, problems, skipped):
    keys = {"E": "integral", "I": "intensity", "W": "width_hz", "W2": "width_hz", "W1": "width_indirect_hz",
            "Ja": "active_coupling", "T1": "t1_s", "T2": "t2_s", "Diff": "diffusion"}
    for key, field in keys.items():
        m = re.search(rf"[, ]{key}=\s*({NUMBER})", line)
        if two and key == "W":
            continue
        if (float(m[1]) if m else None) != s[field] and not (two and " S=" in line):
            problems.append(f"{tag}: {key} differs in “{line[:60]}”")
    for key, field in ([("J1", "couplings_indirect"), ("J2", "couplings")] if two else [("J", "couplings")]):
        m = re.search(rf"[, ]{key}=(.*?)(?=[, ]\s*[A-Za-z]\w*=|$)", line)
        want = [float(re.match(rf"\s*({NUMBER})", v)[1]) for v in re.split(r",(?![^(]*\))", m[1]) if v.strip()] if m else []
        if want != [c["value"] for c in s[field]]:
            problems.append(f"{tag}: {key} differs in “{line[:60]}”: {want}")
    if two:
        head = line.split(",")[0]
        if "<" in head or head.count("/") != 1:
            skipped["cross-peak with unusual labels"] += 1
            return
        for side, position in zip(re.split(r"\s", head)[0].split("/"), s["at"], strict=True):
            if len(position["labels"]) > 1 or not position["labels"]:
                got = position["shift"]
                if position["labels"] or float(side) != got:
                    skipped["cross-peak with alternatives"] += 1
            elif side.strip() != position["labels"][0]:
                problems.append(f"{tag}: “{side}” read as {position['labels'][0]}")
    else:
        m = re.match(rf"({NUMBER})(?:-({NUMBER}))?", line)
        if (float(m[1]), m[2] and float(m[2])) != (s["at"][0]["shift"], s["at"][0]["until"]):
            problems.append(f"{tag}: shift differs in “{line[:60]}”")
        m = re.search(r"[, ]S=([^, ]*)", line)
        if ((m[1] or None) if m else None) != s["multiplicity"]:
            problems.append(f"{tag}: multiplicity differs in “{line[:60]}”")
        m = re.search(r"[, ]L=(.*?)\s*(?=[, ]\s*[A-Za-z]\w*=|$)", line)
        if m and not re.search(r'[(<]', m[1]):
            if [x.strip() for x in m[1].split(",") if x.strip()] != s["at"][0]["labels"]:
                problems.append(f"{tag}: labels differ in “{line[:60]}”")


def rounded(record):
    """What survives writing: shifts with four digits, couplings with two."""
    text = json.loads(json.dumps(record))
    for s in text["assignment"]:
        s["shift"] = s["shift"] and round(s["shift"], 4)
    for c in text["couplings"]:
        c["value"] = round(c["value"], 2)
    for spectrum in text["spectra"]:
        for s in spectrum["signals"]:
            for p in s["at"]:
                p["shift"], p["until"] = (v and round(v, 4) for v in (p["shift"], p["until"]))
            for c in s["couplings"] + s["couplings_indirect"]:
                c["value"] = round(c["value"], 2)
            s["active_coupling"] = s["active_coupling"] and round(s["active_coupling"], 2)
    text["model"], text["version"] = None, ""
    text["temperature_k"] = text["temperature_k"] and round(text["temperature_k"], 2)
    text["authors"], text["remarks"] = [], []
    return text


def main():
    program, *paths = sys.argv[1:]
    files = [f for p in map(Path, paths) for f in (sorted(p.rglob("*.sdf")) if p.is_dir() else [p])]
    files = [f for f in files if b"<NMREDATA_" in f.read_bytes()]
    failures, records, written, unreadable, refused, skipped = 0, 0, 0, 0, Counter(), Counter()
    for file in files:
        problems = []
        with tempfile.TemporaryDirectory() as folder:
            done = subprocess.run([program, file, folder], capture_output=True, text=True)
            lines = [json.loads(line) for line in done.stdout.splitlines()]
            if done.returncode or not lines:
                problems.append(done.stderr.strip() or "no record found")
            text = file.read_text(encoding="latin-1").replace("\r\n", "\n").replace("\r", "\n")
            for n, line in enumerate(lines):
                records += 1
                if "error" in line:
                    problems.append(line["error"]["message"])
                    continue
                mol = molecule(text)
                if mol is None:
                    problems.append("RDKit cannot read the file")
                    continue
                compare_structure(mol, line["record"]["structure"], problems)
                compare_tags(tags(text), line["record"], problems, skipped)
                if line["not_writable"]:
                    refused[re.sub("“.*?”", "“...”", line["not_writable"].split(": ", 1)[1])] += 1
                    continue
                written += 1
                new = Path(folder, f"{n}.nmredata.sdf")
                # A structure RDKit refuses in the original as well (five bonds at a carbon) is no fault of the writer.
                mols = [m for m in Chem.SDMolSupplier(str(new), sanitize=readable(mol), removeHs=False)]
                unreadable += not readable(mol)
                if len(mols) != 1 or mols[0] is None:
                    problems.append("RDKit cannot read the written file")
                    continue
                again = json.loads(subprocess.run([program, new], capture_output=True, text=True).stdout)["record"]
                first, second = rounded(line["record"]), rounded(again)
                for key in first:
                    if first[key] != second[key]:
                        problems.append(f"written and read again, {key} differs: {str(first[key])[:200]} {str(second[key])[:200]}")
                check = []
                compare_structure(molecule(new.read_text()), again["structure"], check)
                compare_tags(tags(new.read_text()), again, check, Counter())
                problems += [f"written file: {c}" for c in check]
        failures += bool(problems)
        if problems:
            print(f"{file.name[-90:]}: {len(problems)} differences")
            for p in problems[:4]:
                print("    ", p[:300])
    print(f"{len(files)} files, {records} records, {len(files) - failures} without differences, {written} written again")
    print(f"{unreadable} of the written structures were chemically impossible in the original already")
    print("not written:", dict(refused))
    print("left to the reader alone:", dict(skipped))
    sys.exit(failures > 0)


if __name__ == "__main__":
    main()
