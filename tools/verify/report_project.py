"""A project read from its journal, after docs/project-format.md, and the structures of its SDF. For check_report.py."""

import json
import re
import sqlite3
from collections import deque
from decimal import ROUND_HALF_UP, Decimal

USUAL = {"hmbc": 3, "cosy": 3, "one_bond": 1}
KIND = {"hmbc": "HMBC", "cosy": "COSY", "one_bond": "HSQC"}
STATUS = {
    "en": {"used": "used", "held": "held back", "rejected": "rejected"},
    "de": {"used": "verwendet", "held": "zurückgehalten", "rejected": "verworfen"},
}


# What a conclusion is drawn from.
# What a structure follows from. Integrals, lines of the 1H spectrum, other spectra and names are those of today.
SETTLED = ("atom", "link", "bond", "rule", "fragment", "search", "peak")


def fixed(value, digits=2):
    """Rounded as by hand, from the decimal digits and not from the binary ones."""
    return str(Decimal(repr(round(value, 9))).quantize(Decimal(1).scaleb(-digits), ROUND_HALF_UP))


def signed(value):
    return ("−" if value < 0 else "+") + fixed(abs(value), 1)


# ---------------------------------------------------------------------------------------------------------------- the project


class Project:
    def __init__(self, path, as_declared=False):
        """With `as_declared` the names and protons are those of the conclusion as well: its sentences speak of them."""
        with sqlite3.connect(f"file:{path}?mode=ro", uri=True) as db:
            self.journal = [json.loads(e) for (e,) in db.execute("SELECT entry FROM journal ORDER BY step")]
        self.fold(len(self.journal))
        now = self.state
        standing = [c for c in self.all("outcome") if not c["withdrawn"]]
        self.conclusion = standing[-1] if standing else None
        self.reviews = [r for r in self.all("review") if self.conclusion and r["of"] == self.conclusion["id"]]
        self.changed_since, self.renamed, self.protons_moved = False, {}, 0
        if self.conclusion:
            # All outputs show the entries a conclusion was drawn from, whatever became of them.
            name = self.conclusion["id"]
            made = [k for k, e in enumerate(self.journal) for c in e["changes"] if c["id"] == name and c["before"] is None]
            self.fold(made[-1] + 1)
            then = self.state
            counts = lambda e: e["type"] in SETTLED and not (e["type"] == "peak" and beside(now.get(e["spectrum"])))
            old, self.protons_moved = follow(then, now)
            bare = lambda entries: {i: essence(e, entries) for i, e in entries.items() if counts(e)}
            self.changed_since = bare(old) != bare(now)
            self.renamed = {e["label"]: now[i]["label"] for i, e in then.items() if e["type"] == "atom" and i in now and now[i]["label"] != e["label"]}
            if as_declared:
                self.state = {**{i: e for i, e in now.items() if not counts(e)}, **{i: e for i, e in then.items() if counts(e)}}
            elif self.changed_since:
                given = {i: now[i]["label"] for i, e in then.items() if e["type"] == "atom" and i in now and now[i].get("named")}
                old = {i: {**e, "label": given.get(i, e["label"])} if e["type"] == "atom" else e for i, e in old.items()}
                self.renamed = {then[i]["label"]: name for i, name in given.items() if then[i]["label"] != name}
                self.state = {**{i: e for i, e in now.items() if not counts(e)}, **{i: e for i, e in old.items() if counts(e)}}
            else:
                self.fold(len(self.journal))
        self.atoms = self.all("atom")
        self.links = [l for l in self.all("link") if l["kind"] != "one_bond"]
        self.run = self.basis()

    def fold(self, upto):
        """The entries after so many steps, with what the app had proposed and who changed the settings."""
        self.state, self.proposed = {}, {"link": {}, "hydrogens": {}, "hybrid": {}, "atom": {}}
        self.at_step, self.settings_by, self.removed, self.reasons = {}, {}, set(), {}
        for entry in self.journal[:upto]:
            command = (entry["command"] or {}).get("cmd", "")
            for change in entry["changes"]:
                new, old, name = change["after"], change["before"], change["id"]
                if new is None:
                    self.state.pop(name, None)
                    if command.endswith(".remove") and name in self.proposed["link"]:
                        self.removed.add(name)
                    continue
                self.state[name] = new
                self.removed.discard(name)
                if new["type"] == "link" and not decided(new["origin"]):
                    self.proposed["link"][name] = new
                own = {"peak": ("role", "at"), "atom": ("shift", "proton_shifts", "charge")}.get(new["type"], ())
                if own and decided(new["origin"]) and (not old or any(old[k] != new[k] for k in own) or new["type"] == "peak"):
                    self.reasons[name] = entry["why"]
                if new["type"] == "atom":
                    if not decided(new["origin"]):
                        self.proposed["atom"][name] = new
                    for part in ("hydrogens", "hybrid"):
                        if not decided(new[part]["origin"]):
                            self.proposed[part][name] = new[part]
                if new["type"] == "search":
                    for key in new:
                        if new[key] != (old or DEFAULTS).get(key, DEFAULTS.get(key)):
                            self.settings_by[key] = (entry["actor"], entry["why"])
            self.at_step[entry["step"]] = self.relevant()

    def all(self, kind):
        number = lambda e: int(re.sub(r"\D", "", e["id"]) or 0)
        return sorted((e for e in self.state.values() if e["type"] == kind), key=number)

    def relevant(self):
        """What a search depends on."""
        keep = {
            "atom": ("element", "hydrogens", "hybrid", "charge", "valence", "equivalent"),
            "link": ("kind", "a", "b", "reach"),
            "bond": ("a", "b"),
            "rule": ("atoms", "count", "n", "of"),
            "fragment": ("mode", "atoms", "bonds"),
        }
        out = {}
        for e in self.state.values():
            if e["type"] not in keep or (e["type"] == "link" and e["status"] != "used") or e.get("mode") == "off":
                continue
            part = {k: e[k]["allowed"] if k in ("hydrogens", "hybrid", "valence") and e[k] else e[k] for k in keep[e["type"]]}
            out[e["id"]] = json.dumps(part, sort_keys=True)
        return out

    def present(self):
        """Searches made with exactly the entries the report shows, the best last."""
        now, wanted = self.relevant(), {**DEFAULTS, **self.state.get("search", {})}
        same = lambda r: all(r["settings"].get(k, v) == wanted[k] for k, v in DEFAULTS.items()) and self.at_step.get(r["of_step"]) == now
        ended = [r for r in self.all("run") if r["state"] == "done" and r["outcome"] not in ("not_run", "failed") and same(r)]
        return sorted(ended, key=lambda r: r["outcome"] in ("solutions", "no_solution"))

    def basis(self):
        """The search the structure comes from: the one the conclusion names, or one of these entries. Never just the last one."""
        runs = {r["id"]: r for r in self.all("run")}
        if self.conclusion:
            return runs.get(self.conclusion.get("run"))
        found = [r for r in self.present() if r["structures"] > 0]
        return found[-1] if found else None

    def ranking(self):
        found = [k for k in self.all("ranking") if self.run and k["run"] == self.run["id"]]
        return found[-1] if found else None

    def brought(self):
        """Bonds of the structure the opened record came with, as long as each atom of the project is one of its atoms."""
        for drawn in self.all("fragment"):
            ids = [a["is"] for a in drawn["atoms"]]
            if drawn["origin"]["from"] == "imported" and set(ids) == {a["id"] for a in self.atoms}:
                return {frozenset((ids[b["a"]], ids[b["b"]])) for b in drawn["bonds"]}
        return None

    def settings(self):
        return self.run["settings"] if self.run else {**DEFAULTS, **self.state.get("search", {})}

    def label(self, name):
        return self.state[name]["label"]

    def position(self, name):
        atom = self.state[name]
        label = atom["label"][1:] if atom["element"] == "C" else atom["label"]
        # C-3a is position 3a, unless there is a C3a as well.
        if re.match(r"-\d", label) and not any(a["label"] == "C" + label[1:] for a in self.all("atom")):
            label = label[1:]
        return label.replace("'", "′")

    def called(self, name):
        atom = self.state[name]
        return atom["label"] if atom["shift"] is None else f"{atom['label']} ({fixed(atom['shift'])})"

    def ends(self, link):
        """Shifts on the sides a and b. Which axis of a COSY shows which proton follows from the distances alone."""
        peak = self.state.get(link["peak"] or "")
        near = lambda name, to: min(self.state[name]["proton_shifts"], key=lambda s: abs(s - to), default=None)
        if link["kind"] != "cosy":
            a = [[self.state[i]["shift"]] for i in link["a"]]
            b = [[near(i, peak["at"][1])] if peak else self.state[i]["proton_shifts"] for i in link["b"]]
            return a, b, peak and peak["at"]
        if not peak:
            return *([self.state[i]["proton_shifts"] for i in link[s]] for s in "ab"), None
        away = lambda side, to: sum(abs(near(i, to) - to) for i in link[side]) / len(link[side])
        y, x = peak["at"]
        if away("a", y) + away("b", x) > away("a", x) + away("b", y):
            y, x = x, y
        return [[near(i, y)] for i in link["a"]], [[near(i, x)] for i in link["b"]], [y, x]

    def side(self, ids, shifts):
        names = [fixed(s) if s is not None else self.position(i) for i, of in zip(ids, shifts) for s in (of or [None])]
        return ", ".join(n for k, n in enumerate(names) if k == 0 or n != names[k - 1])

    def short(self, link):
        """`HMBC 0.93 / 163.11`"""
        a, b, _ = self.ends(link)
        return f"{KIND[link['kind']]} {self.side(link['b'], b)} / {self.side(link['a'], a)}"

    def long(self, link):
        """`HMBC H-C13 – C2 (0.93/163.11)`"""
        a, b, at = self.ends(link)
        names = lambda ids: "/".join(self.label(i) for i in ids)
        one = lambda side, place: side[0][0] if len(side) == 1 and side[0] and side[0][0] is not None else place
        where = f" ({fixed(one(b, at[1]))}/{fixed(one(a, at[0]))})" if at else ""
        return f"{KIND[link['kind']]} H-{names(link['b'])} – {names(link['a'])}{where}"


def name_of(candidate):
    """Tautomers can share an InChIKey, so the SMILES belongs to it."""
    return candidate["key"], candidate["smiles"]


def without_maker(value):
    """What an entry says, without who made it, for what reason and what was measured for it."""
    if not isinstance(value, dict):
        return value
    return {k: without_maker(v) for k, v in value.items() if k not in ("origin", "basis", "measured")}


def essence(entry, entries):
    """The same without names, and shifts as far as anybody reads them."""
    value = without_maker(entry)
    if entry["type"] == "atom":
        group = entry["equivalent"]
        value = {k: v for k, v in value.items() if k not in ("label", "named")}
        value["equivalent"] = sorted(i for i, e in entries.items() if group and e["type"] == "atom" and e["equivalent"] == group)
        value["proton_shifts"] = [round(s, 5) for s in entry["proton_shifts"]]
    if entry["type"] == "peak":
        value["at"] = [round(x, 5) for x in entry["at"]]
    return value


def beside(spectrum):
    """A spectrum no correlation and no carbon comes from: 1H in one dimension, or no NMR at all."""
    return bool(spectrum) and len(spectrum["axes"]) == 1 and spectrum["axes"][0]["nucleus"] in (None, "1H")


def follow(then, now):
    """The entries of then with their protons where a new reference has put them. Carbons that moved with one stay where they were."""
    moved = {}
    for i, e in then.items():
        if e["type"] == "spectrum" and i in now:
            moved[i] = [b - a if x["nucleus"] == "1H" else 0 for a, b, x in zip(e["reference"], now[i]["reference"], e["axes"])]
    went = [round(b - a, 5) for i, e in then.items() if e["type"] == "atom" and i in now for a, b in zip(e["proton_shifts"], now[i]["proton_shifts"])]
    by = max((x for m in moved.values() for x in m), key=lambda x: (went.count(round(x, 5)), abs(x)), default=0)
    by = by if went.count(round(by, 5)) > went.count(0) or not by else 0
    out = {}
    for i, e in then.items():
        if e["type"] == "atom":
            e = {**e, "proton_shifts": [s + by for s in e["proton_shifts"]]}
        elif e["type"] == "peak" and e["spectrum"] in moved:
            e = {**e, "at": [x + m for x, m in zip(e["at"], moved[e["spectrum"]] + [0, 0])]}
        out[i] = e
    return out, by


def decided(origin):
    return origin["from"] in ("human", "ai")


DEFAULTS = {"engine": "lsd", "long_range": 0, "forbidden_rings": [], "bredt": True, "extra_lsd": "", "manual_lsd": None}


class Structure:
    """A structure of the SDF, with the atoms of the project by their positions."""

    def __init__(self, record, project):
        lines = record.split("\n")
        n, m = int(lines[3][:3]), int(lines[3][3:6])
        tags = dict(re.findall(r"> <(\w+)>\n(.*?)\n\n", record, re.S))
        self.key, self.smiles = tags["INCHIKEY"], tags["SMILES"]
        by_name = {project.position(a["id"]).replace("′", "'"): a["id"] for a in project.atoms}
        rows = [line.split() for line in tags["ASSIGNMENT"].splitlines()]
        self.atom = {int(r[0]): by_name.get(r[1]) for r in rows}
        self.predicted = {by_name.get(r[1]): None if r[3] == "-" else float(r[3]) for r in rows}
        near = {i: [] for i in range(1, n + 1)}
        self.bonds = set()
        for line in lines[4 + n : 4 + n + m]:
            x, y = int(line[:3]), int(line[3:6])
            near[x].append(y)
            near[y].append(x)
            self.bonds.add(frozenset((self.atom[x], self.atom[y])))
        self.steps = {}
        for start in near:
            found, open_ = {start: 0}, deque([start])
            while open_:
                i = open_.popleft()
                for j in near[i]:
                    if j not in found:
                        found[j] = found[i] + 1
                        open_.append(j)
            self.steps.update({(self.atom[start], self.atom[j]): d for j, d in found.items()})

    def span(self, kind, a, b):
        steps = self.steps.get((a, b))
        return None if steps is None else steps + (2 if kind == "cosy" else 1)

    def length(self, link):
        pairs = [(a, b) for a in link["a"] for b in link["b"]]
        pairs = [p for p in pairs if p[0] != p[1]] or pairs
        found = [self.span(link["kind"], a, b) for a, b in pairs]
        return min((n for n in found if n is not None), default=None)
