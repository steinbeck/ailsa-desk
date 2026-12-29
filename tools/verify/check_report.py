#!/usr/bin/env python3
"""Takes a report apart sentence by sentence and compares each one with the project it speaks of.

    AILSA_DESK_LOOK=<folder> cargo test -p desk-app --test truth       (LSD and chemistry needed)
    python tools/verify/check_report.py <folder>

Whoever reads a report has nothing else. So a sentence no rule (report_rules.py) knows is an error, like one that is wrong; and whatever a
person or an AI decided has to be in the report. The project is read from its journal by the code here, after
docs/project-format.md (report_project.py); shifts, axes, distances and counts are worked out again. Only the standard library is needed.
"""

import re
import sys
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path

from report_project import DEFAULTS, STATUS, USUAL, Project, Structure, decided, fixed, name_of, signed
from report_rules import RULES

class Page(HTMLParser):
    """The document as a list of (heading, kind, text or cells)."""

    BLOCKS = {"p", "li", "dt", "dd", "h1", "h2", "tr"}

    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.blocks, self.heading, self.open, self.skip = [], "", None, 0
        self.feed(text)

    def handle_starttag(self, tag, attrs):
        if tag in ("svg", "style", "title"):
            self.skip += 1
        elif self.skip:
            return
        elif tag in self.BLOCKS:
            self.open = [tag, [""]]
        elif self.open and tag in ("td", "th"):
            self.open[1].append("")
        elif self.open and tag in ("br", "small"):
            self.open[1][-1] += "\n"

    def handle_endtag(self, tag):
        if tag in ("svg", "style", "title"):
            self.skip -= 1
        elif self.open and tag == self.open[0]:
            cells = ["\n".join(filter(None, (re.sub(r"\s+", " ", l).strip() for l in c.split("\n")))) for c in self.open[1]]
            if tag == "h2":
                self.heading = cells[0]
            self.blocks.append((self.heading, tag, cells[1:] if tag == "tr" else cells[0]))
            self.open = None

    def handle_data(self, data):
        if self.open and not self.skip:
            self.open[1][-1] += data


HEADINGS = {
    "What it rests on": "support", "Worauf es sich stützt": "support",
    "What is open": "open", "Was offen ist": "open",
    "What has to be known about it": "checks", "Was man dazu wissen muss": "checks",
    "Strongest rival": "rival", "Stärkster Rivale": "rival",
    "Attempt to refute it": "review", "Versuch, es zu widerlegen": "review",
    "Assignment": "assignment", "Zuordnung": "assignment",
    "Spectra": "spectra", "Spektren": "spectra",
    "Correlations": "correlations", "Korrelationen": "correlations",
    "What went into the search": "inputs", "Was in die Suche einging": "inputs",
    "What is entered so far": "inputs", "Was bisher eingetragen ist": "inputs",
    "How it was found": "method", "Wie es gefunden wurde": "method",
}  # fmt: skip

def in_a_table(position):
    """3, 3a, 4, then O1."""
    number = re.match(r"\d+", position)
    return (not number, int(number[0]) if number else 0, position)


class Case:
    def __init__(self, folder, name, language):
        self.name, self.language = f"{name} ({language})", language
        self.project = Project(folder / f"{name}.ailsadesk")
        self.declared = Project(folder / f"{name}.ailsadesk", as_declared=True)
        self.page = Page((folder / f"{name}-{language}.html").read_text())
        self.report_text = "\n".join(b[2] if isinstance(b[2], str) else " | ".join(b[2]) for b in self.page.blocks)
        self.structures = {}
        sdf = folder / f"{name}.sdf"
        if sdf.exists() and self.project.atoms:
            records = [r for r in sdf.read_text().split("$$$$\n") if r.strip()]
            self.structures = {(s.key, s.smiles): s for s in (Structure(r, self.project) for r in records)}
        ranking = self.project.ranking()
        best = ranking["best"] if ranking else []
        # Without a conclusion the report speaks of the structure the file came with, otherwise of the first candidate.
        self.brought = None if (self.project.conclusion or {}).get("key") else self.project.brought()
        own = next((k for k, s in self.structures.items() if s.bonds == self.brought), None)
        first = own if self.brought is not None else name_of(best[0]) if best else None
        concluded = self.project.conclusion or {}
        wanted = (concluded["key"], concluded["smiles"]) if concluded.get("key") else first
        self.best = best
        self.ranked = next((c for c in best if name_of(c) == wanted), None) if self.project.run else None
        self.structure = self.structures.get(wanted) if self.ranked else None
        self.rival = next((c for c in best if name_of(c) != wanted), None) if self.ranked else None
        self.failed = []
        self.seen = Counter()
        self.usual = ""

    def fail(self, words):
        self.failed.append(words)

    def text(self, value):
        return value[self.language]

    def who(self, origin):
        """How somebody is called after "by"."""
        if origin.get("from") == "human" or origin.get("who") == "human":
            return {"en": "a person", "de": "einem Menschen"}[self.language]
        return origin.get("model") or origin.get("by")

    def used(self, kind=None):
        return [l for l in self.project.links if l["status"] == "used" and kind in (None, l["kind"])]

    def held(self, test):
        """Correlations held back whose length in the structure passes the test."""
        held = [l for l in self.project.links if l["status"] == "held"]
        return [l for l in held if self.structure and (n := self.structure.length(l)) is not None and test(n)]

    def report_text_of(self, words):
        """The line these words stand in."""
        return next(l for l in self.report_text.split("\n") if words in l)

    def compare_list(self, said, names):
        """What a list like `A, B and 3 more` holds, compared with all the names it should come from."""
        more = re.search(r" (?:and|und) (\d+) (?:more|weitere)$", said)
        if more:
            said = said[: more.start()]
        joined = " and " if self.language == "en" else " und "
        rest = said
        found = []
        for name in sorted(names, key=len, reverse=True):
            if name in rest:
                rest = rest.replace(name, "", 1)
                found.append(name)
        left = re.sub(rf"[,\s]|{joined.strip()}", "", rest)
        if left:
            return f"does not belong there: {left}"
        total = len(found) + (int(more[1]) if more else 0)
        return total == len(names) or f"{total} instead of {len(names)}"

    # The sentences.
    def run(self):
        blocks = [(HEADINGS.get(h, h) if h else "head", tag, text) for h, tag, text in self.page.blocks]
        facts = None
        for where, tag, text in blocks:
            if tag == "h2":
                if where not in HEADINGS.values():
                    self.fail(f"unknown heading: {text}")
            elif tag == "tr":
                if text and not (where, "head") in self.seen:
                    self.seen[(where, "head")] = 1
                else:
                    self.row(where, text)
            elif tag == "dt":
                facts = text
            elif tag == "dd":
                self.sentence(f"fact:{facts}", text)
            else:
                self.sentence(where, text)
        self.complete()
        self.language_of_it()
        return self.failed

    def sentence(self, where, text):
        text = text.strip()
        if not text:
            return
        self.seen[where] += 1
        # What a statement rests on stands in brackets behind it.
        refs = None
        if where in ("support", "open", "review") and (m := re.search(r" \[([^\[\]]*)\]$", text)):
            text, refs = text[: m.start()], m[1]
        # Behind a sentence of the conclusion stands how its atoms are called today.
        if where in ("support", "open"):
            text = self.later_names(text)
        if where == "checks":
            # Objections stand first, each with this word.
            text = re.sub(r"^(Objection|Einwand): ", "", text)
        fitting = [(m, check) for r, place, check in RULES if place in (None, where.split(":")[0]) and (m := r[self.language].fullmatch(text))]
        if where in ("support", "open"):
            self.statement(where, text, refs, known=bool(fitting))
        if where == "review" and not fitting:
            return self.finding(text, refs)
        if not fitting:
            if where not in ("support", "open"):
                self.fail(f"no rule knows this sentence ({where}): {text}")
            return
        today = self.project
        for match, check in fitting:
            # A sentence of the conclusion is about the names and shifts it was declared with.
            self.project = self.declared if where in ("support", "open") else today
            try:
                answer = check(self, *match.groups())
            except (KeyError, IndexError, ValueError, TypeError, StopIteration, AttributeError) as e:
                answer = f"speaks of something that is not there: {e!r}"
            self.project = today
            if answer is not True and answer is not None:
                self.fail(f"wrong ({where}): {text}" + (f"\n        {answer}" if answer else ""))

    def later_names(self, text):
        """The sentence as declared. The report has to say which of its atoms were renamed, all of them and no other."""
        renamed = self.project.renamed
        told = re.search(r" \((?:Renamed since|Inzwischen umbenannt): (.*)\.\)$", text)
        text = text[: told.start()] if told else text
        word = "|".join(rf"(?<![\w'′]){re.escape(n)}(?![\w'′])" for n in sorted(renamed, key=len, reverse=True)) or r"(?!)"
        between = {"en": "is now", "de": "heißt jetzt"}[self.language]
        wanted = {f"{n} {between} {renamed[n]}" for n in re.findall(word, text)}
        if wanted != set(told[1].split(", ") if told else []):
            self.fail(f"should tell the names {wanted}: {text} {told and told[0]}")
        return text

    def statement(self, where, text, refs, known):
        """A sentence of the conclusion: as it was declared, or the same one of the app in the other language."""
        c = self.project.conclusion
        both = {t[self.language]: {t["en"], t["de"]} for t in c.get("both", [])}
        same = both.get(text, {text})
        found = [s for s in c[where] if s["text"] in same]
        if not found:
            self.fail(f"not in the conclusion ({where}): {text}")
            return
        self.seen[(where, found[0]["text"])] += 1
        if text in both and not known:
            self.fail(f"a sentence of the app that no rule knows ({where}): {text}")
        if text not in both and known:
            self.fail(f"a sentence of the app in the wrong language or without translation ({where}): {text}")
        self.evidence(where, text, refs, self.names(found[0]["refs"]))

    def names(self, refs):
        """How the report calls the things a statement rests on."""
        names = {}
        for i in refs:
            e = self.project.state.get(i)
            if e and e["type"] == "link":
                names[i] = self.project.short(e)
            elif e and e["type"] == "atom":
                names[i] = e["label"] if e["shift"] is None else f"{e['label']} {fixed(e['shift'])}"
            elif e and e["type"] == "peak":
                kind = {"carbon": "13C", "proton": "1H"}.get(k := self.project.state[e["spectrum"]]["kind"], k.upper())
                names[i] = f"{kind} {' / '.join(fixed(x) for x in reversed(e['at']))}"
            elif e and e["type"] == "run":
                place = [r["id"] for r in self.project.all("run")].index(i) + 1
                names[i] = f"{'search' if self.language == 'en' else 'Suche'} {place}"
        return names

    def finding(self, text, refs):
        """What a second AI found, word for word."""
        found = [f for r in self.project.reviews for f in r["findings"] if f["text"] == text]
        if not found:
            return self.fail(f"no second AI said this: {text}")
        self.seen[("review", text)] += 1
        self.evidence("review", text, refs, self.names(found[0]["refs"]))

    def evidence(self, where, text, refs, names):
        if (refs is None) != (not names):
            self.fail(f"evidence missing or invented ({where}): {text}: {refs}")
        elif refs and (answer := self.compare_list(refs, list(names.values()))) is not True:
            self.fail(f"evidence of: {text}\n        {answer}")

    def row(self, where, cells):
        self.seen[f"{where} rows"] += 1
        try:
            answer = {"assignment": self.position, "correlations": self.correlation}[where](cells)
        except (KeyError, IndexError, ValueError, TypeError) as e:
            answer = f"cannot be read: {e!r}"
        if answer:
            self.fail(f"row ({where}) {' | '.join(cells)}\n        {answer}")

    def position(self, cells):
        p = self.project
        atom = next((a for a in p.atoms if p.position(a["id"]) == cells[0]), None)
        if not atom:
            return "no such atom"
        self.seen[("position", atom["id"])] += 1
        kind = "/".join(atom["element"] + ("H" if h else "") + (str(h) if h > 1 else "") for h in atom["hydrogens"]["allowed"])
        plain = cells[2].translate(str.maketrans("₂₃₄", "234"))
        predicted = self.structure.predicted.get(atom["id"]) if self.structure else None
        expected = {
            "shift": (cells[1], "" if atom["shift"] is None else fixed(atom["shift"])),
            "type": (plain, kind),
            "hybridisation": (cells[3], "/".join(atom["hybrid"]["allowed"])),
            "protons": ([re.match(r"[\d.]*", l)[0] for l in cells[4].split("\n") if l], [fixed(s) for s in atom["proton_shifts"]]),
            "predicted": (cells[7], "" if predicted is None else fixed(predicted)),
        }
        for column, partner in ((5, "cosy"), (6, "hmbc")):
            expected[partner] = (cells[column], self.partners(atom["id"], partner))
        if predicted is not None and abs(float(cells[8].rstrip("*").replace("−", "-")) - (predicted - atom["shift"])) > 0.056:
            return f"deviation should be {signed(predicted - atom['shift'])}"
        wrong = [f"{k}: {a!r} should be {b!r}" for k, (a, b) in expected.items() if a != b]
        for line, shift in zip(cells[4].split("\n"), atom["proton_shifts"]):
            if (m := re.search(r", ([a-z]+)(?: \(([\d., ]+)\))?$", line)) and m[1] not in ("overlapped", "überlagert"):
                here = [r["multiplet"] for r in p.all("range") if r["to"] - 0.005 <= shift <= r["from"] + 0.005 and r["multiplet"]]
                if not any(x["pattern"] == m[1] and ", ".join(fixed(j, 1) for j in x["couplings"]) == (m[2] or "") for x in here):
                    wrong.append(f"no such multiplet at {shift}: {line}")
        return "; ".join(wrong)

    def partners(self, atom, kind):
        """`2, 4 (7)`: partners of the protons here; in brackets where other atoms fit as well."""
        sure, unsure = set(), set()
        for link in self.used(kind):
            most = (link["reach"] or [0, USUAL[kind]])[1]
            pairs = [(a, b) for a in link["a"] for b in link["b"]]
            near = [q for q in pairs if q[0] != q[1] and (not self.structure or (self.structure.span(kind, *q) or 99) <= most)]
            pairs = near or pairs
            into = sure if len(pairs) == 1 else unsure
            for a, b in pairs:
                into.update([a] if b == atom else [])
                into.update([b] if kind == "cosy" and a == atom else [])
        order = lambda ids: ", ".join(
            sorted({self.project.position(i) for i in ids}, key=in_a_table)
        )
        return " ".join(filter(None, (order(sure), f"({order(unsure - sure)})" if unsure - sure else "")))

    def correlation(self, cells):
        p = self.project
        kind, proton, other, noise, status, bonds, why = cells
        status, *chosen = status.split("\n")
        name = f"{kind} {proton} / {other}"
        links = [l for l in p.links if p.short(l) == name]
        problems = []
        # Two cross-peaks of a record may say the same: each has a line of its own.
        links = [l for l in links if not self.seen[("correlation", l["id"])]] or links
        for link in links:
            peak = p.state.get(link["peak"] or "")
            n = self.structure.length(link) if self.structure else None
            limit = (link["reach"] or [0, USUAL[link["kind"]]])[1]
            star = "*" if n and n > USUAL[link["kind"]] else ""
            # A reason somebody gave stands before what was measured; the ratio to the noise has a column of its own.
            said = [self.text(link[part]) for part in ("basis", "measured") if link.get(part)]
            measured = next(filter(None, (re.match(r"(\d+) × (?:noise|Rauschen)", s) for s in said)), None)
            rest = [re.sub(r"^\d+ × (noise|Rauschen)[,; ]*", "", s) for s in said]
            strength = fixed(peak["snr"], 0) if peak and peak["snr"] is not None else ""
            was = p.proposed["link"].get(link["id"])
            by = []
            if decided(link["origin"]):
                who = {"en": "a person", "de": "ein Mensch"}[self.language] if link["origin"]["from"] == "human" else link["origin"]["model"]
                if was and was["status"] == link["status"]:
                    who += {"en": ", as the app", "de": ", wie die App"}[self.language]
                elif was:
                    who += {"en": "; the app: ", "de": "; die App: "}[self.language] + STATUS[self.language][was["status"]]
                by = [who]
            wanted = {
                "noise": (noise, strength),
                "noise in the reason": (measured[1] if measured and strength else "", strength if measured else ""),
                "status": (status, STATUS[self.language][link["status"]]),
                "chosen by": (chosen, by),
                "bonds": (bonds, "" if n is None else f"{n}{star}"),
                "why": (why, "; ".join(filter(None, rest))),
            }
            wrong = [f"{k}: {a!r} should be {b!r}" for k, (a, b) in wanted.items() if a != b]
            if link["status"] == "used" and n and n > limit and not self.long_allowed():
                wrong.append(f"used, but {n} bonds long in the structure")
            if not wrong:
                self.seen[("correlation", link["id"])] += 1
                return ""
            problems.append("; ".join(wrong))
        return " / ".join(problems) or "no such correlation"

    def long_allowed(self):
        return self.project.run and self.project.run["settings"]["long_range"] > 0

    def complete(self):
        """Nothing essential may be missing."""
        p, text = self.project, self.report_text
        for link in p.links:
            if self.seen[("correlation", link["id"])] != 1:
                self.fail(f"correlation {link['id']} {p.short(link)} stands {self.seen[('correlation', link['id'])]} times in the table")
        for atom in p.atoms:
            if (atom["shift"] is not None or atom["proton_shifts"]) and self.seen[("position", atom["id"])] != 1:
                self.fail(f"atom {atom['label']} is missing in the assignment")
        for where in ("support", "open"):
            for s in (p.conclusion or {}).get(where, []):
                if self.seen[(where, s["text"])] != 1:
                    self.fail(f"statement of the conclusion missing or repeated ({where}): {s['text']}")
        for review in p.reviews:
            for finding in review["findings"]:
                if not self.seen[("review", finding["text"])]:
                    self.fail(f"what a second AI found is missing: {finding['text']}")
        if self.seen["verdict"] != len(p.reviews):
            self.fail(f"{self.seen['verdict']} verdicts of a second AI in the report, {len(p.reviews)} in the project")
        if p.conclusion and self.seen["checked"] != 1:
            self.fail("the report does not say whether a second AI has checked the conclusion")
        # Every decision has its line: this counts them, the rules above compared their words.
        expected = Counter()
        for atom in p.atoms:
            expected["hydrogens"] += decided(atom["hydrogens"]["origin"])
            expected["hybrid"] += decided(atom["hybrid"]["origin"])
            expected["valence"] += bool(atom["valence"] and decided(atom["valence"]["origin"]))
            expected["charge"] += atom["charge"] != 0
            was = p.proposed["atom"].get(atom["id"])
            changed = not was or any(was[k] != atom[k] for k in ("shift", "proton_shifts"))
            expected["atom"] += decided(atom["origin"]) and changed
        for link in p.all("link"):
            expected["link"] += decided(link["origin"])
        expected["bond"] = len(p.all("bond"))
        expected["rule"] = len(p.all("rule"))
        carbon = [s["id"] for s in p.all("spectrum") if s["kind"] == "carbon"]
        expected["peak"] = sum(q["spectrum"] in carbon and decided(q["origin"]) for q in p.all("peak"))
        s = p.settings()
        for key in ("extra_lsd", "forbidden_rings", "manual_lsd", "long_range"):
            expected[key] = int(bool(s[key]))
        searched = bool(p.run or self.ranked or "InChIKey" in text)
        expected["bredt off"], expected["bredt on"] = int(not s["bredt"]), int(s["bredt"] and searched)
        if searched == any(h in text for h in ("What is entered so far", "Was bisher eingetragen ist")):
            self.fail("the heading says the wrong thing about whether there was a search")
        for key, n in expected.items():
            if self.seen[("decision", key)] != n:
                self.fail(f"decisions of the kind “{key}”: {self.seen[('decision', key)]} in the report, {n} in the project")
        if p.changed_since and not self.seen["changed since"]:
            self.fail("entries were changed after the conclusion, and the report does not say so")
        if bool(p.protons_moved) != bool(self.seen["protons moved"]):
            self.fail(f"the protons moved by {p.protons_moved} with a new reference, and the report says otherwise")
        if p.run and p.at_step[p.run["of_step"]] != p.relevant() and not self.seen["changed after the search"]:
            self.fail("entries were changed after the search, and the report does not say so")
        used = [l for l in self.used() if l["reach"] and l["reach"][1] > USUAL[l["kind"]]]
        for link in used:
            if text.count(p.short(link)) < 2:
                self.fail(f"the longer reach of {p.short(link)} is not said")

    def language_of_it(self):
        own = {s["text"] for w in ("support", "open") for s in (self.project.conclusion or {}).get(w, [])}
        for _, tag, block in self.page.blocks:
            for text in [block] if isinstance(block, str) else block:
                if m := re.search(r"\b1 (structures|hydrogens|correlations|steps|bonds|atoms|searches)\b|\b1 (Strukturen|Wasserstoffe|Korrelationen|Schritte|Bindungen|Atome|Suchen)\b", text):
                    self.fail(f"one is not many: “{m[0]}” in: {text}")
                if text not in own and (m := re.search(r"\b(you|your|Du|Dir|Dich|Deine?\w*)\b", text)):
                    self.fail(f"addresses the reader (“{m[0]}”): {text}")
                if m := re.search(r"(?<![\w-])(?:src|ai|[abfiklnoprstv])\d+(?![\w.])", text):
                    self.fail(f"an inner name (“{m[0]}”): {text}")
                if re.search(r"(^|[(\[])\s*[;,]", text):
                    self.fail(f"begins with a comma: {text}")


def journal_text(folder, name):
    """List and table of the text for journals have to name every proton with one shift, and what overlaps as overlapped."""
    project = Project(folder / f"{name}.ailsadesk")
    listed, failed = (folder / f"{name}-acs.txt").read_text(), []
    rows, position = [], None
    for line in (folder / f"{name}-jnp.txt").read_text().splitlines():
        cells = line.split("\t")
        if len(cells) > 3 and cells[0] != "position":
            position = cells[0] or position
            if m := re.match(r"(\d+\.\d\d)(?:, (\w+))?", cells[2]):
                rows.append((position, m[1], m[2] == "ovl"))
    protons = [(project.position(a["id"]), s) for a in project.atoms for s in a["proton_shifts"]]
    if Counter(p for p, _ in protons) != Counter(r[0] for r in rows):
        failed.append(f"the table has the protons {Counter(r[0] for r in rows)}, the atom list {Counter(p for p, _ in protons)}")
    entries = []
    for text in re.findall(r"(\d+\.\d\d(?:–\d+\.\d\d)?) \(([^)]*)\)", (listed.split("1H NMR") + [""])[1].split("\n")[0]):
        high, _, low = text[0].partition("–")
        entries.append((float(high), float(low or high), bool(low), re.findall(r"H-([\w′']+)", text[1]), text))
    for position, shift, overlapped in rows:
        there = [e for e in entries if position in e[3] and (e[1] - 0.02 <= float(shift) <= e[0] + 0.02 if e[2] else text_of(e) == shift)]
        if len(there) != 1:
            failed.append(f"H-{position} at {shift} of the table stands {len(there)} times in the list")
        elif overlapped != (len(there[0][3]) > 1 and there[0][2]) and overlapped:
            failed.append(f"H-{position} at {shift} is overlapped in the table and alone in the list")
    for e in entries:
        inside = [r for r in rows if r[0] in e[3] and e[1] - 0.02 <= float(r[1]) <= e[0] + 0.02]
        if not e[3] and protons:
            failed.append(f"no proton belongs to {e[4]}")
        if len(inside) > 1 and any(not r[2] for r in inside) and e[2]:
            failed.append(f"{e[4]} holds several signals, and the table does not say so")
    formula = re.search(r"H(\d+)", project.state["sample"]["formula"])
    total = sum(int(n) for e in entries for n in re.findall(r"\b(\d+)H\b", e[4][1]))
    if entries and total != int(formula[1]):
        failed.append(f"the list adds up to {total} H")
    return failed, len(rows) + len(entries)


def text_of(entry):
    return entry[4][0]


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    names = sorted(p.stem for p in folder.glob("truth-*.ailsadesk"))
    if not names:
        sys.exit(f"no projects in {folder}")
    bad = 0
    for name in names:
        if (folder / f"{name}-acs.txt").exists():
            failed, count = journal_text(folder, name)
            bad += len(failed)
            print(f"{'FAILED ' if failed else 'ok     '} {name}, text for journals: {count} signals")
            for words in failed:
                print(f"      - {words}")
        for language in ("en", "de"):
            case = Case(folder, name, language)
            failed = case.run()
            bad += len(failed)
            count = sum(n for k, n in case.seen.items() if isinstance(k, str))
            print(f"{'FAILED ' if failed else 'ok     '} {case.name}: {count} sentences and rows")
            for words in failed:
                print(f"      - {words}")
    print(f"{bad} failed" if bad else "every sentence agrees with its project")
    sys.exit(1 if bad else 0)
