"""Reads what the app wrote with other programs: RDKit, the csv, zipfile and xml modules of Python.

    AILSA_DESK_LOOK=<folder> cargo test -p desk-app --test output --test pictures --test truth     (LSD and chemistry needed)
    python check_output.py <folder>

Needs RDKit. Prints one line per check and ends with an error if one fails.
"""

import csv
import io
import json
import re
import sys
import zipfile
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path
from xml.etree import ElementTree

from rdkit import Chem
from rdkit.Chem.rdMolDescriptors import CalcMolFormula

from report_project import Project, fixed

folder = Path(sys.argv[1])
failed = []


def check(name, ok, more=""):
    print(("ok      " if ok else "FAILED  ") + name + (f": {more}" if more else ""))
    if not ok:
        failed.append(name)


def protons_named(record, project):
    """Whether each COSY of a record names the two protons its peak lies at, and how many there are."""
    shift = {}
    for line in record.GetProp("NMREDATA_ASSIGNMENT").splitlines():
        label, value, *_ = [p.strip() for p in line.rstrip("\\").split(",")]
        shift[label] = float(value)
    said = []
    for line in record.GetProp("NMREDATA_2D_1H_NJ_1H").splitlines() if record.HasProp("NMREDATA_2D_1H_NJ_1H") else []:
        if m := re.match(r"(\([^)]*\)|[^/=,]+)/(\([^)]*\)|[^/=,]+)(,|$)", line.rstrip("\\")):
            said.append([sorted({shift[l] for l in re.split(r"[,\s]+", side.strip("() "))}) for side in m.groups()[:2]])
    near = lambda a, b: len(a) == len(b) and all(abs(x - y) < 0.02 for x, y in zip(a, b))
    # An opened record may say which of two protons at a carbon it is; the project keeps only the carbon.
    among = lambda a, b: bool(b) and all(any(abs(x - y) < 0.02 for x in a) for y in b)
    wanted = []
    for link in project.links:
        if link["kind"] == "cosy" and link["status"] == "used":
            a, b, _ = project.ends(link)
            taken_over = link["origin"]["from"] == "imported" and not link["peak"]
            wanted.append([sorted({s for of in side for s in of}) for side in (a, b)] + [among if taken_over else near])
    fits = len(said) == len(wanted) and all(any(w[2](w[0], s[0]) and w[2](w[1], s[1]) for s in said) for w in wanted)
    return fits, len(said) if fits else f"{said} should be {[w[:2] for w in wanted]}"


def long_range(record, project):
    """Whether a record holds the correlations of the HMBC the project used: as many of them at each carbon."""
    shift, atoms = {}, {}
    for line in record.GetProp("NMREDATA_ASSIGNMENT").splitlines():
        label, value, *at = [p.strip() for p in line.rstrip("\\").split(",")]
        # 777.777 stands for a shift nobody knows.
        shift[label] = [] if value.startswith("777.7") else [f"{float(value):.1f}"]
        atoms[label] = {a.lstrip("H") for a in at}
    said = Counter()
    for line in record.GetProp("NMREDATA_2D_13C_NJ_1H").splitlines() if record.HasProp("NMREDATA_2D_13C_NJ_1H") else []:
        if m := re.match(r"(\([^)]*\)|[^/=,]+)/(\([^)]*\)|[^/=,]+)(,|$)", line.rstrip("\\")):
            a, b = [re.split(r"[,\s]+", side.strip("() ")) for side in m.groups()[:2]]
            # An opened record may list what is left of the coupling over one bond; the project makes no correlation of it.
            if not (len(a) == len(b) == 1 and atoms[a[0]] == atoms[b[0]]):
                said[tuple(sorted({s for label in a for s in shift[label]}))] += 1
    of = {a["id"]: a["shift"] for a in project.atoms}
    used = [l for l in project.links if l["kind"] == "hmbc" and l["status"] == "used"]
    wanted = Counter(tuple(sorted({f"{of[i]:.1f}" for i in l["a"] if of[i] is not None})) for l in used)
    return said == wanted, len(used) if said == wanted else f"{dict(said - wanted)} too many, {dict(wanted - said)} missing"


report = json.loads((folder / "report.json").read_text())
structure = report["structure"]

# Structures: RDKit computes the keys from the drawing and from both SMILES.
supplier = Chem.SDMolSupplier()
supplier.SetData((folder / "candidates.sdf").read_text())
molecules = list(supplier)
check("SDF: every record is read", all(molecules) and len(molecules) == report["place"][1], len(molecules))
check("SDF: InChIKeys agree", all(Chem.MolToInchiKey(m) == m.GetProp("INCHIKEY") for m in molecules))
check("SDF: formula", {CalcMolFormula(m) for m in molecules} == {report["formula"]})
first = molecules[0]
rows = [line.split() for line in first.GetProp("ASSIGNMENT").splitlines()]
shifts = {row[1]: row[2] for row in rows}
expected = {p["name"]: fixed(p["shift"]) for p in report["positions"] if p["shift"] is not None}
check("SDF: assignment", {k: v for k, v in shifts.items() if v != "-"} == expected, len(expected))
elements = all(
    first.GetAtomWithIdx(int(row[0]) - 1).GetSymbol() == ("C" if row[1].isdigit() else re.match("[A-Z][a-z]?", row[1])[0])
    for row in rows
)
check("SDF: positions sit on the right elements", elements)
hydrogens = {p["name"]: p["hydrogens"] for p in report["positions"]}
check("SDF: hydrogens", all(first.GetAtomWithIdx(int(r[0]) - 1).GetTotalNumHs() in hydrogens[r[1]] for r in rows))

lines = list(csv.DictReader(io.StringIO((folder / "candidates.smi").read_text()), delimiter="\t"))
for column in ("smiles", "assigned_smiles"):
    keys = [Chem.MolToInchiKey(Chem.MolFromSmiles(line[column])) for line in lines]
    check(f"SMILES: InChIKeys of {column}", keys == [line["inchikey"] for line in lines])
assigned = Chem.MolFromSmiles(lines[0]["assigned_smiles"])
in_sdf = {int(r[1]): first.GetAtomWithIdx(int(r[0]) - 1) for r in rows if r[1].isdigit()}


def surroundings(atom, name):
    return sorted((name(n), str(b.GetBondType())) for b in atom.GetBonds() for n in [b.GetOtherAtom(atom)])


by_index = {int(r[0]) - 1: int(r[1]) if r[1].isdigit() else 0 for r in rows}
same = all(
    surroundings(a, lambda n: n.GetAtomMapNum()) == surroundings(in_sdf[a.GetAtomMapNum()], lambda n: by_index[n.GetIdx()])
    for a in assigned.GetAtoms()
    if a.GetAtomMapNum()
)
check("SMILES: the maps are the positions of the SDF", same)

# NMReDATA: the molfile by RDKit, the tags by a few lines of our own.
supplier = Chem.SDMolSupplier()
supplier.SetData((folder / "record.nmredata.sdf").read_text())
(record,) = supplier
check("NMReDATA: structure", Chem.MolToInchiKey(record) == structure["key"])
tags = {n: record.GetProp(n) for n in record.GetPropNames() if n.startswith("NMREDATA_")}
parts = {n: [line.rstrip("\\").strip() for line in v.splitlines() if line.strip("\\ ")] for n, v in tags.items()}
labels = {}
for line in parts["NMREDATA_ASSIGNMENT"]:
    label, shift, *atoms = [p.strip() for p in line.split(",")]
    labels[label] = (float(shift), [int(a.lstrip("H")) - 1 for a in atoms], atoms[0].startswith("H"))
carbons = {k[1:]: v[0] for k, v in labels.items() if not v[2]}
check("NMReDATA: shifts", carbons == {k: float(v) for k, v in expected.items()}, len(carbons))
elements = all(record.GetAtomWithIdx(i).GetSymbol() == "C" for v in labels.values() for i in v[1])
bonded = all(record.GetAtomWithIdx(i).GetTotalNumHs() > 0 for v in labels.values() if v[2] for i in v[1])
check("NMReDATA: signals sit on carbons, protons on carbons with hydrogen", elements and bonded)
protons = sum(int(m[1]) for line in parts["NMREDATA_1D_1H"] for m in [re.search(r"N=(\d+)", line)] if m)
check("NMReDATA: protons", protons == 18, protons)


def pairs(tag):
    """Both sides as sets of atoms of the molfile; brackets hold alternatives."""
    found = set()
    for line in parts[tag]:
        m = re.match(r"(\([^)]*\)|[^/=,]+)/(\([^)]*\)|[^/=,]+)(,|$)", line)
        if m:
            sides = [re.split(r"[,\s]+", side.strip("() ")) for side in m.groups()[:2]]
            found.add(tuple(frozenset(i for label in side for i in labels[label][1]) for side in sides))
    return found


place = {a["id"]: i for i, a in enumerate(structure["atoms"])}
for tag, kind in (("NMREDATA_2D_13C_NJ_1H", "hmbc"), ("NMREDATA_2D_1H_NJ_1H", "cosy"), ("NMREDATA_2D_13C_1J_1H", "one_bond")):
    used = {
        tuple(frozenset(place[s["atom"]] for s in c[side]) for side in ("a", "b"))
        for c in report["correlations"]
        if c["kind"] == kind and c["status"] == "used"
    }
    check(f"NMReDATA: correlations of the {kind}", pairs(tag) == used, len(used))

# The projects of check_report.py: every structure and record they gave. The drawing always looks like one of cis and trans; the
# file has to say that this is not known, or other programs read a geometry nobody determined.
projects = sorted(folder.glob("truth-*.sdf"))
check("SDF of the projects", len(projects) > 10, len(projects))
for path in projects:
    supplier = Chem.SDMolSupplier()
    supplier.SetData(path.read_text())
    if path.name.endswith(".nmredata.sdf"):
        project = Project(path.with_name(path.name.replace(".nmredata.sdf", ".ailsadesk")))
        (record,) = supplier
        if project.conclusion:
            check(f"{path.name}: InChIKey", Chem.MolToInchiKey(record) == project.conclusion["key"])
        check(f"{path.name}: protons of the COSY", *protons_named(record, project))
        check(f"{path.name}: correlations of the HMBC", *long_range(record, project))
    else:
        keys = [(Chem.MolToInchiKey(m), m.GetProp("INCHIKEY")) for m in supplier]
        check(f"{path.name}: InChIKeys agree", all(a == b for a, b in keys), len(keys))

# Table of shifts.
table = list(csv.DictReader(io.StringIO((folder / "shifts.csv").read_bytes().decode("utf-8"), newline="")))
check("CSV: a row for each position", [r["position"] for r in table] == [p["name"].replace("′", "'") for p in report["positions"]])
fits = all(
    abs(float(r["predicted_ppm"]) - float(r["shift_ppm"]) - float(r["deviation_ppm"])) < 0.016 for r in table if r["shift_ppm"]
)
check("CSV: deviation is predicted minus observed", fits)
mean = [abs(float(r["deviation_ppm"])) for r in table if r["deviation_ppm"]]
check("CSV: mean deviation as reported", abs(sum(mean) / len(mean) - structure["mean"]) < 0.01, f"{sum(mean) / len(mean):.2f}")
lists = [r for r in table if r["proton_shifts_ppm"]]
check(
    "CSV: lists of protons are equally long",
    all(len({r[k].count(";") for k in ("proton_shifts_ppm", "multiplicities", "couplings_hz")}) == 1 for r in lists),
)

# Text for journals: the three forms say the same.
word = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
for name in ("acs", "rsc", "wiley", "jnp"):
    text = (folder / f"{name}.txt").read_text()
    root = ElementTree.fromstring(zipfile.ZipFile(folder / f"{name}.docx").read("word/document.xml"))
    in_word = "".join(t.text or "" for t in root.iter(f"{word}t"))
    html = re.sub(r"(?s)<title>.*?</title>", "", (folder / f"{name}.html").read_text())
    in_html = re.sub(r"<[^>]+>", "", html).replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&")
    plain = [re.sub(r"\s", "", t).replace("ᵃ", "a").replace("ᵇ", "b") for t in (text, in_word, in_html)]
    check(f"{name}: text, Word and HTML agree", plain[0] == plain[1] == plain[2])
    if name != "jnp":
        protons = sum(int(n) for n in re.findall(r"(\d+)H[,)]", text.split("\n")[0]))
        carbons = len(re.findall(r"\d+\.\d", text.split("\n")[1].split("δ")[1]))
        check(f"{name}: numbers of H and C", (protons, carbons) == (18, 14), f"{protons} H, {carbons} C")

# Report: an HTML parser looks for what must not be there and follows every link.
class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tags, self.ids, self.links, self.bad, self.style = set(), [], [], [], []
        self.inside = ""

    def handle_starttag(self, tag, attrs):
        self.tags.add(tag)
        self.inside = tag
        self.style += [value for name, value in attrs if name in ("style", "clip-path", "fill", "filter", "mask")]
        for name, value in attrs:
            if name == "id":
                self.ids.append(value)
            elif name in ("href", "src", "action", "xlink:href"):
                self.links.append(value)
            if name.startswith("on") or name in ("srcdoc", "formaction"):
                self.bad.append(name)

    def handle_endtag(self, tag):
        self.inside = ""

    def handle_data(self, data):
        if self.inside == "style":
            self.style.append(data)


for name in ("en", "de", "hostile"):
    text = (folder / f"report-{name}.html").read_text()
    page = Page()
    page.feed(text)
    active = page.tags & {"script", "img", "iframe", "object", "embed", "form", "link", "base", "image", "foreignobject"}
    outside = [link for link in page.links if not link.startswith("#")]
    loaded = [u for u in re.findall(r"(?:url\(|@import)([^)]{0,40})", " ".join(page.style)) if not u.startswith(("data:font/otf", "#"))]
    check(f"report {name}: nothing active, nothing from outside", not (active or outside or page.bad or loaded), active or loaded)
    check(f"report {name}: names are used once", len(page.ids) == len(set(page.ids)), len(page.ids))
    dead = {link[1:] for link in page.links} - set(page.ids)
    check(f"report {name}: links lead somewhere", not dead, len(page.links))
    check(f"report {name}: language", f'lang="{"de" if name == "de" else "en"}"' in text[:100])
    check(f"report {name}: forbids scripts and loading", "default-src 'none'" in text[:400])

# Picture: the marks lie where the numbers on the axes say. Everything is read from the SVG alone.
svg = ElementTree.parse(folder / "hmbc.svg").getroot()
space = "{http://www.w3.org/2000/svg}"
groups = {g.get("id"): g for g in svg.iter(f"{space}g") if g.get("id")}


def scale(group, across):
    """Position on the paper to ppm, from the first and the last long tick and the numbers beside them."""
    ticks = re.findall(r"M([-\d.]+) ([-\d.]+)[hv]6", group.find(f"{space}path").get("d"))
    places = sorted(float(t[across]) for t in ticks)
    numbers = []
    for t in group.findall(f"{space}text"):
        value = (t.text or "").replace("−", "-")
        if re.fullmatch(r"-?[\d.]+", value):
            place = float(t.get("xy"[across])) - (4 if across else 0)
            numbers.append((min(places, key=lambda p: abs(p - place)), float(value)))
    (p, a), (q, b) = min(numbers), max(numbers)
    return lambda place: a + (place - p) * (b - a) / (q - p)


to_proton, to_carbon = scale(groups["axis-x"], 0), scale(groups["axis-y"], 1)
clipped = [g for g in svg.iter(f"{space}g") if "peaks" in (g.get("clip-path") or "")][0]
marks = {m.groups() for p in clipped.iter(f"{space}path") for m in [re.match(r"M([-\d.]+) ([-\d.]+)m", p.get("d"))] if m}
drawn = sorted((to_carbon(float(y)), to_proton(float(x))) for x, y in marks)
listed = sorted(map(tuple, json.loads((folder / "hmbc-peaks.json").read_text())))
check("SVG: as many marks as peaks", len(drawn) == len(listed), len(drawn))
worst = [max(min(abs(d[k] - p[k]) for p in listed if abs(d[1 - k] - p[1 - k]) < (0.3, 0.02)[1 - k]) for d in drawn) for k in (0, 1)]
check("SVG: positions agree with the peak list", worst[0] < 0.05 and worst[1] < 0.003, f"13C {worst[0]:.3f}, 1H {worst[1]:.4f} ppm")

print(f"{len(failed)} failed" if failed else "everything agrees")
sys.exit(1 if failed else 0)
