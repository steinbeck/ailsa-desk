"""The sentences a report may contain, in both languages, each with the way to find out whether it is true. For check_report.py.

A rule gets the case and what the brackets of its pattern hold. It returns True or nothing if the sentence is true, otherwise what
is wrong with it.
"""

import re
from collections import Counter

from report_project import KIND, STATUS, USUAL, decided, fixed, name_of, signed

RULES = []


def rule(en, de=None, where=None):
    """A sentence in both languages; the function says whether it is true, or returns what it should be."""

    def add(check):
        RULES.append(({"en": re.compile(en, re.S), "de": re.compile(de or en, re.S)}, where, check))
        return check

    return add


def number(words):
    return float(words.replace("−", "-"))


def near(said, value, digits=1):
    return abs(number(said) - value) <= 0.51 * 10**-digits or f"should be {fixed(value, digits)}"


def equal(said, value):
    return str(said) == str(value) or f"should be {value}"


# ------------------------------------------------------------------------------------------------------------------- the head


@rule(r"Structure report · (?:(.*) · )?(\d{4}-\d\d-\d\d)", r"Strukturbericht · (?:(.*) · )?(\d{4}-\d\d-\d\d)", "head")
def _(c, title, day):
    return equal(title or "", c.project.state.get("project", {}).get("title", ""))


KINDS = [
    ("proposal", "Proposed structure", "Vorgeschlagene Struktur"),
    ("undecided", "Undecided: several structures fit", "Unentschieden: mehrere Strukturen passen"),
    ("nothing_fits", "No structure found fits the data", "Keine gefundene Struktur passt zu den Daten"),
    ("not_enough_data", "The data are not sufficient", "Die Daten reichen nicht aus"),
    (None, "No conclusion yet", "Noch kein Schluss gezogen"),
]


@rule("(Refuted: )?(" + "|".join(k[1] for k in KINDS) + ")", "(Widerlegt: )?(" + "|".join(k[2] for k in KINDS) + ")", "head")
def _(c, refuted, words):
    if bool(refuted) != (gravest(c) == "refuted"):
        return f"the verdict of a second AI is {gravest(c)}"
    kind = next(k[0] for k in KINDS if words in k)
    # Whatever is concluded has to rest on a search made with exactly the entries shown.
    named = (c.project.conclusion or {}).get("run")
    if named and named not in [r["id"] for r in c.project.present()]:
        return f"it rests on the search {named}, made with other entries"
    if kind is None and c.brought is not None:
        return "the structure shown is that of the opened file"
    return equal(kind, (c.project.conclusion or {}).get("kind"))


@rule(r"Structure from the file", r"Struktur aus der Datei", "head")
def _(c):
    return (c.project.conclusion is None and c.brought is not None) or "not so"


@rule(
    r"Shown is the structure the opened file came with\. No conclusion has been drawn yet\."
    r"(?: The search finds it as well, on place (\d+) of (\d+)\.)?",
    r"Zu sehen ist die Struktur, die in der geöffneten Datei stand\. Ein Schluss ist noch nicht gezogen\."
    r"(?: Auch die Suche findet sie, auf Platz (\d+) von (\d+)\.)?",
    "head",
)
def _(c, place, n):
    if c.project.conclusion or c.brought is None:
        return "not so"
    found = c.ranked["rank"] if c.ranked else None
    return equal(place, found) if place is None or found is None else equal([place, n], [str(found), str(c.project.run["structures"])])


@rule(r"(.+) drew this conclusion\.", r"(.+) hat diesen Schluss gezogen\.", "head")
def _(c, who):
    origin = c.project.conclusion["origin"]
    person = {"en": "A person", "de": "Ein Mensch"}[c.language]
    return equal(who, person if origin["from"] == "human" else origin["model"])


def gravest(c):
    """The verdict that counts if several second AIs looked at the conclusion."""
    order = ["holds", "objections", "refuted"]
    return max((r["verdict"] for r in c.project.reviews), key=order.index, default=None)


CHECKED = [
    (None, r"No second AI has checked this conclusion\.", r"Keine zweite KI hat diesen Schluss geprüft\."),
    (
        "holds",
        r"A second AI tried to refute this conclusion and did not succeed\. That is no proof\.",
        r"Eine zweite KI hat versucht, diesen Schluss zu widerlegen, ohne Erfolg\. Das ist kein Beweis\.",
    ),
    (
        "objections",
        r"A second AI has objections to this conclusion\. They stand under “Attempt to refute it”\.",
        r"Eine zweite KI hat Einwände gegen diesen Schluss\. Sie stehen unter „Versuch, es zu widerlegen“\.",
    ),
    (
        "refuted",
        r"A second AI finds that this conclusion contradicts the data\. Its reasons stand under “Attempt to refute it”\.",
        r"Eine zweite KI findet, dass dieser Schluss den Daten widerspricht\. Ihre Gründe stehen unter „Versuch, es zu widerlegen“\.",
    ),
]


@rule("(" + "|".join(k[1] for k in CHECKED) + ")", "(" + "|".join(k[2] for k in CHECKED) + ")", "head")
def _(c, words):
    c.seen["checked"] += 1
    if not c.project.conclusion:
        return "there is no conclusion"
    said = next(k[0] for k in CHECKED if re.fullmatch(k[1 if c.language == "en" else 2], words))
    return equal(said, gravest(c))


VERDICTS = [
    ("holds", "It was not refuted.", "Es wurde nicht widerlegt."),
    ("objections", "Objections remain.", "Einwände bleiben."),
    ("refuted", "It contradicts the data.", "Es widerspricht den Daten."),
]


@rule(
    "(" + "|".join(re.escape(k[1]) for k in VERDICTS) + ") (.+)",
    "(" + "|".join(re.escape(k[2]) for k in VERDICTS) + ") (.+)",
    "review",
)
def _(c, words, who):
    review = c.project.reviews[c.seen["verdict"]]
    c.seen["verdict"] += 1
    said = next(k[0] for k in VERDICTS if words in k)
    return equal([said, who], [review["verdict"], c.who(review["origin"])])


@rule(
    r"There is no search with these entries, so there is no structure and no number to report\.",
    r"Es gibt keine Suche mit diesen Einträgen, deshalb steht hier keine Struktur und keine Zahl\.",
    "head",
)
def _(c):
    # A conclusion that the data do not suffice may stand without one although a search was made before.
    if c.project.run or c.project.present():
        return "there is one"
    return bool(c.project.conclusion or c.project.all("run")) or "nobody searched or concluded anything"


@rule(
    r"The search with these entries was (complete|cut short; until then it had found no structure)(?: and found no structure)?\.",
    r"Die Suche mit diesen Einträgen (?:war (vollständig) und fand keine Struktur|wurde (vorzeitig beendet; bis dahin hatte sie keine Struktur gefunden))\.",
    "head",
)
def _(c, *said):
    run = c.project.run
    if not run or run["structures"]:
        return "there is no such search"
    complete = "complete" in said or "vollständig" in said
    return complete == (run["outcome"] == "no_solution") or f"it ended with {run['outcome']}"


@rule(r"There is no structure to report yet\.", r"Noch gibt es keine Struktur zu berichten\.", "head")
def _(c):
    return c.project.run is None or "there is a search with structures"


@rule(
    r"Shown is the first of (\d+) candidates\. That is an order, not a result\.",
    r"Zu sehen ist der erste von (\d+) Kandidaten\. Das ist eine Reihenfolge, kein Ergebnis\.",
    "head",
)
def _(c, n):
    return equal(n, c.project.run["structures"])


@rule(
    r"Entries were changed after the search this result comes from\.",
    r"Nach der Suche, aus der dieses Ergebnis stammt, wurden Einträge geändert\.",
    "head",
)
def _(c):
    c.seen["changed after the search"] = 1
    return c.project.at_step[c.project.run["of_step"]] != c.project.relevant() or "nothing was changed"


@rule(
    r"Entries were changed after this conclusion was drawn\. The report shows them as they were then; the conclusion says nothing about the changes\.",
    r"Nach diesem Schluss wurden Einträge geändert\. Der Bericht zeigt sie so, wie sie damals waren; über die Änderungen sagt der Schluss nichts\.",
    "head",
)
def _(c):
    c.seen["changed since"] = 1
    return c.project.changed_since or "nothing was changed"


# Facts beside the structure: the name of the fact stands before the text.
@rule(r"([A-Z][A-Za-z0-9+− ]*?) ?, (\d+(?:\.5)?) (?:rings and double bonds|ring or double bond)", r"([A-Z][A-Za-z0-9+− ]*?) ?, (\d+(?:\.5)?) (?:Ringe und Doppelbindungen|Ring oder Doppelbindung)", "fact")
def _(c, formula, n):
    sample = c.project.state["sample"]
    charge = sample["charge"]
    ion = f"{abs(charge) if abs(charge) > 1 else ''}{'+' if charge > 0 else '−'}" if charge else ""
    if formula.replace(" ", "") != sample["formula"] + ion:
        return f"should be {sample['formula']}{ion}"
    formula = sample["formula"]
    count = {e: int(k or 1) for e, k in re.findall(r"([A-Z][a-z]?)(\d*)", formula)}
    # Oxygen and sulfur do not count; hydrogen and halogens take a bond, nitrogen brings one.
    single = sum(count.get(e, 0) for e in ("H", "F", "Cl", "Br", "I"))
    # A nitrogen with a positive charge has one bond more, an oxygen with a negative one has one less.
    rings = (2 * count.get("C", 0) + 2 + count.get("N", 0) - single + charge) / 2
    return float(n) == rings or f"should be {rings}"


@rule(
    r"([\d.]+) ppm mean, ([\d.]+) ppm largest\nright structures of this size usually stay below ([\d.]+) ppm(?:\n(\d+) of (\d+) carbons outside the usual range)?",
    r"([\d.]+) ppm mittlere, ([\d.]+) ppm größte\nrichtige Strukturen dieser Größe bleiben meist unter ([\d.]+) ppm(?:\n(\d+) von (\d+) Kohlenstoffen außerhalb des üblichen Bereichs)?",
    "fact",
)
def _(c, mean, largest, usual, outside, of):
    c.usual = usual
    stars = sum(b[2][-1].endswith("*") for b in c.page.blocks if b[1] == "tr" and len(b[2]) == 9)
    all_ = [abs(d) for d in deviations(c).values()]
    answers = [near(mean, sum(all_) / len(all_)), near(largest, max(all_)), near(mean, c.ranked["mean_deviation"])]
    answers += [equal(outside or 0, stars), equal(of or len(all_), len(all_))]
    return next((a for a in answers if a is not True), True)


def deviations(c, structure=None):
    structure = structure or c.structure
    shift = {a["id"]: a["shift"] for a in c.project.atoms}
    return {i: p - shift[i] for i, p in structure.predicted.items() if i and p is not None and shift.get(i) is not None}


@rule(r"no\. (\d+) of (\d+)", r"Nr\. (\d+) von (\d+)", "fact")
def _(c, rank, total):
    return (int(rank), int(total)) == (c.ranked["rank"], c.project.run["structures"]) or f"should be {c.ranked['rank']}"


@rule(r"the only one; nothing to compare with", r"der einzige; kein Vergleich möglich", "fact")
def _(c):
    return c.project.run["structures"] == 1


@rule(r"complete: these are all structures that fit the entries", r"vollständig: das sind alle Strukturen, die zu den Einträgen passen", "fact")
def _(c):
    return c.project.run["outcome"] == "solutions"


@rule(r"incomplete: other structures may fit as well", r"unvollständig: auch andere Strukturen können passen", "fact")
def _(c):
    return c.project.run["outcome"] != "solutions"


@rule(r"([A-Z]{14}-[A-Z]{10}-[A-Z])", where="fact")
def _(c, key):
    return equal(key, c.ranked["key"])


@rule(r"((?=.*[cC])[A-Za-z0-9@+\-\[\]()=#/\\%.]{8,})", where="fact")
def _(c, smiles):
    return smiles in (c.ranked["smiles"], c.ranked["key"]) or f"should be {c.ranked['smiles']}"


# --------------------------------------------------------------------------------------------- what it rests on, what is open


@rule(
    r"It satisfies all correlations used: (?:(\d+) HMBC)?(?: and )?(?:(\d+) COSY)?\.(?: Longer than usual, as was allowed \(number of bonds\): (.*)\.)?",
    r"Sie erfüllt alle benutzten Korrelationen: (?:(\d+) HMBC)?(?: und )?(?:(\d+) COSY)?\.(?: Länger als üblich, wie es erlaubt war \(Zahl der Bindungen\): (.*)\.)?",
    "support",
)
def _(c, hmbc, cosy, long):
    if (int(hmbc or 0), int(cosy or 0)) != (len(c.used("hmbc")), len(c.used("cosy"))):
        return f"should be {len(c.used('hmbc'))} and {len(c.used('cosy'))}"
    lengths = {l["id"]: c.structure.length(l) for l in c.used()}
    names = [f"{c.project.long(l)}: {lengths[l['id']]}" for l in c.used() if lengths[l["id"]] > USUAL[l["kind"]]]
    return sorted((long or "").split(", ")) == sorted(", ".join(names).split(", ")) or f"longer than usual: {names}"


@rule(
    r"The search was complete: (\d+) structures? satisf(?:y|ies) the entries\.",
    r"Die Suche war vollständig: (\d+) Struktur(?:en)? erfüll(?:t|en) die Einträge\.",
    "support",
)
def _(c, n):
    run = c.project.run
    return (run["outcome"] == "solutions" and int(n) == run["structures"]) or f"{run['outcome']}, {run['structures']}"


@rule(
    r"Its predicted 13C shifts deviate by ([\d.]+) ppm on average over (?:all|(\d+) of its) (\d+) carbons; right structures of this size usually stay below ([\d.]+) ppm\.",
    r"Ihre vorhergesagten 13C-Verschiebungen weichen im Mittel über (?:alle|(\d+) ihrer) (\d+) Kohlenstoffe um ([\d.]+) ppm ab; richtige Strukturen dieser Größe bleiben meist unter ([\d.]+) ppm\.",
    "support",
)
def _(c, *said):
    mean, some, carbons, usual = said if c.language == "en" else (said[2], said[0], said[1], said[3])
    if number(mean) > number(usual):
        return "a bad fit is no support"
    return first_wrong(
        near(mean, c.ranked["mean_deviation"]),
        equal(carbons, len(all_carbons(c))),
        equal(some or carbons, len(deviations(c))),
        equal(usual, c.usual),
    )


def all_carbons(c):
    return [a for a in c.project.atoms if a["element"] == "C"]


@rule(
    r"Strongest rival by all 13C shifts together: (\S+) with a mean deviation of ([\d.]+) ppm\.(?: The rival with the smallest mean deviation is (\S+), ([\d.]+) ppm\.)?",
    r"Stärkster Rivale nach allen 13C-Verschiebungen zusammen: (\S+) mit einer mittleren Abweichung von ([\d.]+) ppm\.(?: Der Rivale mit der kleinsten mittleren Abweichung ist (\S+), ([\d.]+) ppm\.)?",
    "open",
)
def _(c, smiles, mean, closest, least):
    if smiles != c.rival["smiles"]:
        return f"should be {c.rival['smiles']}"
    others = [b for b in c.best if name_of(b) != name_of(c.ranked)]
    nearest = min(others, key=lambda b: b["mean_deviation"])
    if nearest["mean_deviation"] < c.rival["mean_deviation"]:
        return first_wrong(near(mean, c.rival["mean_deviation"]), equal(closest, nearest["smiles"]), near(least or "0", nearest["mean_deviation"]))
    return first_wrong(near(mean, c.rival["mean_deviation"]), closest is None or "no other one has a smaller mean")


# ---------------------------------------------------------------------------------------------- doubts, wherever they stand

ONE = {
    "en": r"(?:the first candidate|candidate (\d+))",
    "de": r"(?:der erste Kandidat|Kandidat (\d+))",
    "bei": r"(?:beim ersten Kandidaten|bei Kandidat (\d+))",
}


OTHER = {
    "en": r"(?: With another assignment of the signals to the same structure, (\d+) of them would be short enough: (.*)\.)?",
    "de": r"(?: Mit einer anderen Zuordnung der Signale zu derselben Struktur wären? (\d+) davon kurz genug: (.*)\.)?",
}


def some_of(c, n, names, of):
    """The file holds one assignment only, so this looks no further than whether the names belong to the list."""
    if n is None:
        return True
    plain = [re.sub(r": \d+$", "", name) for name in of]
    first = re.sub(r" (?:and|und) \d+ (?:more|weitere)$", "", names)
    return (int(n) <= len(of) and any(name in first for name in plain)) or "not among those before"


def about(c, place):
    """These sentences have to speak of the structure of the report."""
    return int(place or 1) == c.ranked["rank"] or f"the report shows candidate {c.ranked['rank']}"


def first_wrong(*answers):
    return next((a for a in answers if a is not True), True)


@rule(
    r"All correlations used count as couplings over two or three bonds\. Not yet searched is what else fits if one of them spans 4 bonds\.",
    r"Alle verwendeten Korrelationen zählen als Kopplungen über zwei oder drei Bindungen\. Noch nicht gesucht ist, was sonst passt, wenn eine davon über 4 Bindungen geht\.",
)
def _(c):
    return first_wrong(not wider(c) or f"longer: {wider(c)}", not_tried(c))


@rule(
    r"Except for (.*), all correlations used count as couplings over two or three bonds\. Not yet searched is what else fits if another one spans 4 bonds\.",
    r"Bis auf (.*) zählen alle verwendeten Korrelationen als Kopplungen über zwei oder drei Bindungen\. Noch nicht gesucht ist, was sonst passt, wenn noch eine über 4 Bindungen geht\.",
)
def _(c, names):
    return first_wrong(c.compare_list(names, [c.project.long(l) for l in wider(c)]), not_tried(c))


def wider(c):
    return [l for l in c.used() if l["reach"] and l["reach"][1] > USUAL[l["kind"]]]


def not_tried(c):
    return not any(r["settings"]["long_range"] for r in c.project.all("run")) or "that was searched"


@rule(
    rf"Correlations held back that span more than four bonds in {ONE['en']}: (.*)\. They speak against it unless they are something else, such as an impurity or noise along a strong signal\.{OTHER['en']}",
    rf"Zurückgehaltene Korrelationen, die {ONE['bei']} über mehr als vier Bindungen gehen: (.*)\. Sie sprechen gegen ihn, sofern sie nichts anderes sind, etwa eine Verunreinigung oder Rauschen entlang eines starken Signals\.{OTHER['de']}",
)
def _(c, place, names, k, others):
    far = [f"{c.project.long(l)}: {c.structure.length(l)}" for l in c.held(lambda n: n > 4)]
    return first_wrong(about(c, place), c.compare_list(names, far), some_of(c, k, others, far))


@rule(
    rf"(\d+) correlations? held back spans? four bonds in {ONE['en']}: (.*)\. That is possible, above all along double bonds or a W-shaped chain, but (?:it|each of them) needs such a reason\.{OTHER['en']}",
    rf"(\d+) zurückgehaltene Korrelation(?:en)? geh(?:t|en) {ONE['bei']} über vier Bindungen: (.*)\. Das kommt vor, vor allem entlang von Doppelbindungen oder in W-Anordnung, aber (?:sie|jede davon) braucht so einen Grund\.{OTHER['de']}",
)
def _(c, n, place, names, k, others):
    four = [c.project.long(l) for l in c.held(lambda n: n == 4)]
    return first_wrong(about(c, place), equal(n, len(four)), c.compare_list(names, four), some_of(c, k, others, four))


def pairs(c, said):
    """`C1–C4, C3–O1 and C5–O2` as pairs of atoms."""
    by_label = {a["label"]: a["id"] for a in c.project.atoms}
    found = re.findall(r"([A-Z][a-z]?\d+'*)–([A-Z][a-z]?\d+'*)", said)
    return [(by_label.get(x), by_label.get(y)) for x, y in found]


@rule(
    r"No correlation leads over (.*)\. These bonds follow (?:only from what is left over|from the LSD lines added by hand or from what is left over)\.",
    r"Über (.*) führt keine Korrelation\. Diese Bindungen ergeben sich (?:nur aus dem|aus den von Hand ergänzten LSD-Zeilen oder aus dem), was übrig bleibt\.",
)
def _(c, said):
    given = {frozenset((b["a"], b["b"])) for b in c.project.all("bond")}
    for a, b in pairs(c, said):
        if frozenset((a, b)) not in c.structure.bonds:
            return "one of them is no bond of the structure"
        if frozenset((a, b)) in given:
            return "one of them was entered"
        # A correlation between two certain atoms next to each other with nothing between them would lead over it.
        if any({*l["a"], *l["b"]} == {a, b} for l in c.used()):
            return "a correlation joins the two"
    if ("LSD" in c.report_text_of(said)) != bool(c.project.settings()["extra_lsd"].strip()):
        return "says too much or too little about lines added by hand"


@rule(r"No correlation supports (.*); that was entered as given\.", r"Keine Korrelation stützt (.*); das wurde als gegeben eingetragen\.")
def _(c, said):
    given = {frozenset((b["a"], b["b"])) for b in c.project.all("bond")}
    return all(frozenset(p) in given for p in pairs(c, said)) or "not entered"


@rule(
    r"No used correlation leads to (.*), (a carbon|carbons) without hydrogen\. (?:It|They) can sit anywhere the other entries leave room\.",
    r"Keine verwendete Korrelation führt zu (.*), (einem Kohlenstoff|Kohlenstoffen) ohne Wasserstoff\. (?:Er kann|Sie können) überall sitzen, wo die anderen Einträge Platz lassen\.",
)
def _(c, names, how_many):
    used = [l for l in c.project.all("link") if l["kind"] == "hmbc" and l["status"] == "used"]
    if not used:
        return "without a used HMBC correlation this says nothing"
    carbons = {a["id"]: a for a in c.project.atoms if a["element"] == "C"}
    led_to = {i for l in used for i in l["a"]}
    groups = {carbons[i]["equivalent"] for i in led_to if i in carbons} - {None}
    joined = {b[x] for b in c.project.all("bond") for x, y in (("a", "b"), ("b", "a")) if b[y] in carbons}
    drawn = {a["is"] for f in c.project.all("fragment") if f["mode"] == "required" for a in f["atoms"]}
    bare = [
        i
        for i, a in carbons.items()
        if a["hydrogens"]["allowed"] == [0] and i not in led_to | joined | drawn and a["equivalent"] not in groups
    ]
    return first_wrong((len(bare) == 1) == (how_many in ("a carbon", "einem Kohlenstoff")) or "one or several", c.compare_list(names, [c.project.called(i) for i in bare]))


@rule(
    r"(?:No candidate|None of the best candidates) has an aromatic ring, although (\d+) carbons lie between 110 and 160 ppm\. An entry may exclude it\.",
    r"(?:Kein Kandidat|Keiner der besten Kandidaten) hat einen aromatischen Ring, obwohl (\d+) Kohlenstoffe zwischen 110 und 160 ppm liegen\. Womöglich schließt ihn ein Eintrag aus\.",
)
def _(c, n):
    there = [a for a in c.project.atoms if a["element"] == "C" and a["shift"] is not None and 110 <= a["shift"] <= 160 and min(a["hydrogens"]["allowed"]) < 2]
    # RDKit writes the atoms of aromatic rings with small letters.
    aromatic = [b["smiles"] for b in c.best if re.search(r"(?<![A-Z])[cnops]", b["smiles"])]
    return first_wrong(equal(n, len(there)), not aromatic or f"{aromatic[0]} has one")


def small_rings(bonds):
    """Every ring of three or four atoms, tried out over all neighbours."""
    near = {}
    for bond in bonds:
        for a in bond:
            near.setdefault(a, set()).update(bond - {a})
    paths = [(a, b, c) for a in near for b in near[a] for c in near[b] - {a}]
    threes = {frozenset(p) for p in paths if p[2] in near[p[0]]}
    fours = {frozenset((*p, d)) for p in paths for d in (near[p[2]] & near[p[0]]) - set(p)}
    return threes, fours


@rule(
    r"(?:The first candidate|Candidate (\d+)) has (.*)\. That occurs but is rare, and the search takes it wherever the entries leave room\.",
    r"(?:Der erste Kandidat|Kandidat (\d+)) hat (.*)\. Das kommt vor, ist aber selten, und die Suche nimmt es überall, wo die Einträge Platz lassen\.",
)
def _(c, place, said):
    by_label = {a["label"]: a["id"] for a in c.project.atoms}
    oxygens = {a["id"] for a in c.project.atoms if a["element"] == "O"}
    threes, fours = small_rings(c.structure.bonds)
    there = threes | fours | {b for b in c.structure.bonds if b <= oxygens and len(b) == 2}
    named = []
    for size, words in re.findall(r"(three|four|drei|vier) (?:atoms|Atomen) \(([^)]*)\)", said):
        ring = frozenset(by_label.get(x) for x in words.split(", "))
        if ring not in (threes if size in ("three", "drei") else fours):
            return f"{words} is no such ring"
        named.append(ring)
    for a, b in re.findall(r"O–O[^(]*\((\S+?)–(\S+?)\)", said):
        named.append(frozenset((by_label.get(a), by_label.get(b))))
    more = re.search(r" (?:and|und) (\d+) (?:more|weitere)$", said)
    total = len(named) + (int(more[1]) if more else 0)
    return first_wrong(about(c, place), set(named) <= there or "not in the structure", total == len(there) or f"{total} instead of {len(there)}")


@rule(
    r"(\d+) correlations? fits? several atoms and leaves? that open: (.*)\.",
    r"(\d+) Korrelation(?:en)? pass(?:t|en) zu mehreren Atomen und l(?:ä|a)ss(?:t|en) das offen: (.*)\.",
)
def _(c, n, names):
    links = [l for l in c.project.all("link") if l["status"] == "used" and max(len(l["a"]), len(l["b"])) > 1]
    return first_wrong(equal(n, len(links)), c.compare_list(names, [c.project.long(l) for l in links]))


# Beside carbon: how many bonds are usual, what else is common, and which neighbours that needs.
BONDS = {
    "S": (2, [(("O", "N"), 1)], "no sulfoxide, no sulfone, no sulfonamide", "kein Sulfoxid, kein Sulfon, kein Sulfonamid"),
    "N": (3, [(("O",), 1)], "no nitro group, no N-oxide", "keine Nitrogruppe, kein N-Oxid"),
    "P": (3, [(("O", "N", "S"), 1)], "no phosphate, no phosphine oxide", "kein Phosphat, kein Phosphanoxid"),
}


@rule(
    r"(.*) (was|were) taken with (\d) bonds: (.*)\. The formula would allow it, and nobody has said that it is not so\.",
    r"(.*) (wurde|wurden) mit (\d) Bindungen angenommen: (.*)\. Die Summenformel ließe es zu, und niemand hat gesagt, dass es nicht so ist\.",
)
def _(c, names, verb, n, without):
    unsaid = [a for a in c.project.atoms if a["valence"] is None and a["charge"] == 0]
    first = re.match(r"[A-Z][a-z]?", names)[0]
    usual, groups, en, de = BONDS[first]
    there = Counter(a["element"] for a in c.project.atoms)
    possible = any(sum(there[p] for p in partners) >= least for partners, least in groups)
    these = [a["label"] for a in unsaid if a["element"] == first]
    answers = (equal(int(n), usual), equal(without, {"en": en, "de": de}[c.language]), equal(possible, True))
    return first_wrong(*answers, equal(verb in ("were", "wurden"), len(these) > 1), c.compare_list(names, these))


@rule(
    r"One structure is left\. That is no proof: it only means that nothing else satisfies these entries, and one wrong entry can exclude the right structure\.",
    r"Eine Struktur ist übrig\. Das ist kein Beweis: Es heißt nur, dass nichts anderes diese Einträge erfüllt, und ein einziger falscher Eintrag kann die richtige Struktur ausschließen\.",
)
def _(c):
    return c.project.run["structures"] == 1


@rule(
    r"Only the constitution was determined\. Nothing is said about stereochemistry\.",
    r"Bestimmt wurde nur die Konstitution\. Über die Stereochemie ist nichts gesagt\.",
)
def _(c):
    return not re.search(r"[@/\\]", c.ranked["smiles"])


@rule(r"Structures with a double bond at a bridgehead were left out \(Bredt's rule\)\.", r"Strukturen mit einer Doppelbindung am Brückenkopf blieben weg \(Bredtsche Regel\)\.")
def _(c):
    return c.project.settings()["bredt"]


@rule(
    r"Lines added to the LSD input by hand took part in the search: (.*)\. The app does not check what they demand, and structures they exclude appear nowhere\.",
    r"Von Hand ergänzte Zeilen der LSD-Eingabe gingen in die Suche ein: (.*)\. Die App prüft nicht, was sie verlangen, und was sie ausschließen, taucht nirgends auf\.",
)
def _(c, lines):
    return equal(lines, one_line(c.project.settings()["extra_lsd"]))


def one_line(text):
    return " / ".join(l.strip() for l in text.splitlines() if l.strip())


@rule(
    r"(One correlation|\d+ correlations) used may span more bonds than usual, because somebody decided so: (.*)\. (?:That|Each) needs a reason, such as a double bond or a W-shaped chain\.",
    r"(Eine|\d+) verwendete Korrelation(?:en)? d(?:a|ü)rf(?:en)? über mehr Bindungen gehen als üblich, weil jemand das so entschieden hat: (.*)\. (?:Das|Jede) braucht einen Grund, etwa eine Doppelbindung oder eine W-Anordnung\.",
)
def _(c, n, names):
    all_ = wider(c)
    count = 1 if n.startswith(("One", "Eine")) else int(n.split()[0])
    if not all(decided(l["origin"]) for l in all_):
        return "nobody decided that"
    return first_wrong(equal(count, len(all_)), c.compare_list(names, [f"{c.project.long(l)}: {l['reach'][1]}" for l in all_]))


@rule(
    rf"(\d+) couplings? over two or three bonds that {ONE['en']} should have w(?:as|ere) not noted: (.*)\. This is a hint only; small couplings give no signal\.",
    rf"(\d+) Kopplung(?:en)? über zwei oder drei Bindungen, die {ONE['de']} haben müsste, (?:ist|sind) nicht verzeichnet: (.*)\. Das ist nur ein Hinweis; kleine Kopplungen geben kein Signal\.",
)
def _(c, n, place, said):
    by_label = {a["label"]: a["id"] for a in c.project.atoms}
    named = re.findall(r"(HMBC|COSY) H-(\w[\w-]*'*) – (?:H-)?(\w[\w-]*'*)", said)
    more = re.search(r"(?:and|und) (\d+) (?:more|weitere)$", said)
    if int(n) != len(named) + (int(more[1]) if more else 0):
        return "the number does not fit the names"
    for kind, h, a in ((k.lower(), by_label[x], by_label[y]) for k, x, y in named):
        if c.structure.span(kind, a, h) not in (2, 3):
            return "not two or three bonds apart"
        for l in c.project.links:
            sides = [(l["a"], l["b"])] + ([(l["b"], l["a"])] if kind == "cosy" else [])
            if l["kind"] == kind and l["status"] != "rejected" and ([a], [h]) in sides:
                return "this one was noted"
    return about(c, place)


@rule(
    rf"(\w+) is off in {ONE['en']}: measured ([\d.]+), predicted ([\d.]+) ppm\. The mean is good, and one or two such carbons occur in right structures as well\.",
    rf"(\w+) liegt {ONE['bei']} daneben: gemessen ([\d.]+), vorhergesagt ([\d.]+) ppm\. Das Mittel ist gut, und ein oder zwei solche Kohlenstoffe kommen auch bei richtigen Strukturen vor\.",
)
def _(c, label, place, seen, expected):
    atom = next(a for a in c.project.atoms if a["label"] == label)
    good = c.ranked["mean_deviation"] <= number(c.usual) or "the mean is not good"
    return first_wrong(about(c, place), near(seen, atom["shift"]), near(expected, c.structure.predicted[atom["id"]]), good)


@rule(
    r"(Even the first candidate|Candidate \d+) fits the 13C shifts badly: ([\d.]+) ppm on average, (\d+) of (\d+) carbons far off\. Right structures of this size usually stay below ([\d.]+) ppm\. The right structure may not be in the list\.",
    r"(Selbst der erste Kandidat|Kandidat \d+) passt schlecht zu den 13C-Verschiebungen: im Mittel ([\d.]+) ppm, (\d+) von (\d+) Kohlenstoffen weit daneben\. Richtige Strukturen dieser Größe bleiben meist unter ([\d.]+) ppm\. Die richtige Struktur fehlt womöglich in der Liste\.",
)
def _(c, name, mean, outside, of, usual):
    place = (re.findall(r"\d+", name) or [1])[0]
    stars = sum(b[2][-1].endswith("*") for b in c.page.blocks if b[1] == "tr" and len(b[2]) == 9)
    return first_wrong(about(c, place), near(mean, c.ranked["mean_deviation"]), equal(outside, stars), equal(of, len(deviations(c))), equal(usual, c.usual))


@rule(
    r"The 13C shifts do not separate the first (\d+) candidates\.(?: .*)?",
    r"Die 13C-Verschiebungen trennen die ersten (\d+) Kandidaten nicht\.(?: .*)?",
)
def _(c, n):
    return equal(n, sum(b["tied"] or b["rank"] == 1 for b in c.best))


@rule(
    r"The formula comes from the data; no exact mass supports it\. If it is wrong, every result is wrong\.",
    r"Die Summenformel stammt aus den Daten; keine exakte Masse stützt sie\. Ist sie falsch, sind alle Ergebnisse falsch\.",
)
def _(c):
    sample = c.project.state["sample"]
    return (not decided(sample["formula_origin"]) and sample["exact_mass"] is None) or "not so"


@rule(
    r"The formula was entered by hand; no exact mass supports it\. If it is wrong, every result is wrong\.",
    r"Die Summenformel wurde von Hand eingetragen; keine exakte Masse stützt sie\. Ist sie falsch, sind alle Ergebnisse falsch\.",
)
def _(c):
    sample = c.project.state["sample"]
    return (sample["formula_origin"]["from"] == "human" and sample["exact_mass"] is None) or "not so"


@rule(
    r"(\d+) correlations? w(?:as|ere) switched on, off, held back or given another reach on the way, (once|\d+ times) in all: (.*?)\.(?: (\d+) of these steps w(?:as|ere) taken back\.)? The entries searched with changed (once|\d+ times) by that, and the app searches along after each change unless that is switched off; (no|\d+) search(?:es)? w(?:as|ere) started on purpose\. A result found by trying needs a reason for each correlation\.",
    r"Unterwegs wurden? (\d+) Korrelation(?:en)? (einmal|\d+-mal) ein- oder ausgeschaltet, zurückgehalten oder in der Reichweite geändert: (.*?)\.(?: (\d+) Schritte? davon wurden? zurückgenommen\.)? Dadurch änderte sich (einmal|\d+-mal), womit gesucht wird, und die App sucht nach jeder Änderung mit, sofern das nicht abgeschaltet ist; eigens gestartet wurden? (keine|\d+) Suchen?\. Ein Ergebnis, das durch Ausprobieren entstand, braucht für jede Korrelation einen Grund\.",
)
def _(c, n, steps, names, back, changed, runs):
    times = lambda words: int((re.findall(r"\d+", words) or [1])[0])
    links, found = [], {"steps": 0, "back": 0, "changed": 0, "runs": 0}
    for entry in c.project.journal:
        command = (entry["command"] or {}).get("cmd", "")
        how = entry["kind"]["kind"]
        found["runs"] += how == "do" and command == "search.start"
        if command == "links.propose":
            continue
        pairs_ = [(x["before"], x["after"]) for x in entry["changes"]]
        pairs_ = [p for p in pairs_ if any(e and e["type"] == "link" and e["kind"] != "one_bond" for e in p)]
        switched = [b for a, b in pairs_ if a and b and (a["status"] != b["status"] or searched(a) != searched(b))]
        links += [b["id"] for b in switched if b["id"] not in links]
        found["changed"] += any(searched(a) != searched(b) for a, b in pairs_)
        found["back" if how in ("undo", "withdraw") else "steps"] += bool(switched)
    return first_wrong(
        equal(n, len(links)),
        equal(times(steps), found["steps"]),
        equal(back or 0, found["back"]),
        equal(times(changed), found["changed"]),
        equal(0 if runs in ("no", "keine") else runs, found["runs"]),
        c.compare_list(names, [c.project.long(c.project.state[i]) for i in links if i in c.project.state]),
    )


def searched(link):
    """What an engine gets of a correlation; the usual reach written down means the same as none."""
    if not link or link["status"] != "used":
        return None
    usual = [3 if link["kind"] == "cosy" else 2, 3]
    return link["a"], link["b"], None if link["reach"] == usual else link["reach"]


@rule(
    rf"By all 13C shifts together another candidate comes first, with ([\d.]+) ppm on average\. For {ONE['en']} it is ([\d.]+) ppm\.",
    rf"Nach allen 13C-Verschiebungen zusammen steht ein anderer Kandidat vorn, mit ([\d.]+) ppm im Mittel\. {ONE['de']} hat ([\d.]+) ppm\.",
)
def _(c, best, place, mean):
    first = next(b for b in c.best if b["rank"] == 1)
    return first_wrong(about(c, place), name_of(first) != name_of(c.ranked) or "it is the first", near(best, first["mean_deviation"]), near(mean, c.ranked["mean_deviation"]))


@rule(
    r"Shifts were entered that are not those of the signals they belong to, in ppm: (.*)\. The comparison with the prediction uses the values entered, not the measured ones\.",
    r"Eingetragen sind Verschiebungen, die nicht die ihrer Signale sind, in ppm: (.*)\. Der Vergleich mit der Vorhersage benutzt die eingetragenen Werte, nicht die gemessenen\.",
)
def _(c, said):
    word = {"en": "signal", "de": "Signal"}[c.language]
    off = []
    for atom in c.project.atoms:
        peak = c.project.state.get(atom["peak"] or "")
        if peak and peak["type"] == "peak" and len(peak["at"]) == 1 and atom["shift"] is not None and abs(atom["shift"] - peak["at"][0]) > 0.1:
            off.append(f"{atom['label']} {fixed(atom['shift'])} ({word} {fixed(peak['at'][0])})")
    return equal(said, ", ".join(off))


@rule(r"The 13C spectrum has no signal at the shift entered, in ppm: (.*)\.", r"Das 13C-Spektrum hat bei der eingetragenen Verschiebung kein Signal, in ppm: (.*)\.")
def _(c, names):
    carbon = {s["id"] for s in c.project.all("spectrum") if s["kind"] in ("carbon", "apt")}
    lines = [p["at"][0] for p in c.project.all("peak") if p["spectrum"] in carbon and p["role"] == "signal"]
    alone = [a for a in all_carbons(c) if not a["peak"] and a["shift"] is not None and all(abs(a["shift"] - x) > 0.1 for x in lines)]
    return c.compare_list(names, [f"{a['label']} {fixed(a['shift'])}" for a in alone])


@rule(
    r"(\d+) of (\d+) carbons ha(?:s|ve) no shift: (.*)\. The mean deviation covers only the other (\d+) and says nothing about (?:it|these)\.",
    r"(\d+) von (\d+) Kohlenstoffen ha(?:t|ben) keine Verschiebung: (.*)\. Die mittlere Abweichung gilt nur für die übrigen (\d+) und sagt über (?:ihn|diese) nichts\.",
)
def _(c, n, of, names, rest):
    bare = [a["label"] for a in all_carbons(c) if a["shift"] is None]
    return first_wrong(equal(n, len(bare)), equal(of, len(all_carbons(c))), equal(rest, len(deviations(c))), c.compare_list(names, bare))


@rule(
    rf"The settings let correlations span more bonds than usual, and in {ONE['en']} (\d+) of those used do: (.*)\. Read as ordinary ones, they would exclude this structure\.",
    rf"Die Einstellungen lassen Korrelationen über mehr Bindungen gehen als üblich, und {ONE['bei']} tun das (\d+) der verwendeten: (.*)\. Als gewöhnliche gelesen, schlössen sie diese Struktur aus\.",
)
def _(c, place, n, names):
    long = [l for l in c.used() if l not in wider(c) and c.structure.length(l) > USUAL[l["kind"]]]
    allowed = c.project.settings()["long_range"]
    return first_wrong(about(c, place), equal(n, len(long)), len(long) <= allowed or f"only {allowed} are allowed", c.compare_list(names, [f"{c.project.long(l)}: {c.structure.length(l)}" for l in long]))


@rule(
    r"Correlations held to fewer bonds than usual: (.*)\. No search with long-range couplings loosens them\.",
    r"Korrelationen, die auf weniger Bindungen festgelegt sind als üblich: (.*)\. Keine Suche mit Fernkopplungen lockert sie\.",
)
def _(c, names):
    narrow = [l for l in c.used() if l["reach"] and l["reach"] != [3 if l["kind"] == "cosy" else 2, 3] and l["reach"][1] <= 3]
    bonds = lambda r: str(r[0]) if r[0] == r[1] else f"{r[0]}–{r[1]}"
    return c.compare_list(names, [f"{c.project.long(l)}: {bonds(l['reach'])}" for l in narrow])


@rule(
    r"(One|\d+) correlations? with (?:a )?strong cross-peaks? w(?:as|ere) rejected \(times the noise\): (.*)\. The search knows nothing of (?:it|them), so more structures may be left than the spectra allow\.",
    r"(Eine|\d+) Korrelation(?:en)? mit starke[mn] Kreuzsignal(?:en)? wurden? verworfen \(mal Rauschen\): (.*)\. Die Suche weiß nichts davon; womöglich bleiben mehr Strukturen, als die Spektren zulassen\.",
)
def _(c, n, names):
    peak = lambda l: c.project.state.get(l["peak"] or "")
    strong = lambda p: p and p["role"] == "signal" and not p["hint"] and (p["snr"] or 0) >= 15
    out = [l for l in c.project.links if l["status"] == "rejected" and decided(l["origin"]) and strong(peak(l))]
    count = 1 if n in ("One", "Eine") else int(n)
    return first_wrong(equal(count, len(out)), c.compare_list(names, [f"{c.project.long(l)}: {fixed(peak(l)['snr'], 0)}" for l in out]))


@rule(
    r"The proton shifts were referenced anew after the conclusion, by ([+−]\d+\.\d+) ppm\. Its sentences give the earlier ones\.",
    r"Die Verschiebungen der Protonen wurden nach dem Schluss neu referenziert, um ([+−]\d+\.\d+) ppm\. Seine Sätze nennen die früheren\.",
)
def _(c, by):
    c.seen["protons moved"] += 1
    moved = c.project.protons_moved
    return equal(by, ("−" if moved < 0 else "+") + fixed(abs(moved), 3))


@rule(
    r"No structure satisfies all entries\. At least one of them is wrong or too strict\.",
    r"Keine Struktur erfüllt alle Einträge\. Mindestens einer davon ist falsch oder zu streng\.",
)
def _(c):
    return (c.project.run["outcome"], c.project.run["structures"]) == ("no_solution", 0) or "there are some, or not everything was searched"


def loose_peaks(c):
    """Strong cross-peaks without a correlation, each with whether the list has a carbon and a proton there."""
    spectra = {s["id"]: s["kind"] for s in c.project.all("spectrum")}
    linked = {l["peak"] for l in c.project.all("link")}
    begun = {c.project.state[p]["spectrum"] for p in linked if p in c.project.state}
    carbons = [a["shift"] for a in all_carbons(c) if a["shift"] is not None]
    protons = [s for a in c.project.atoms for s in a["proton_shifts"]]
    near = lambda x, of, limit: any(abs(x - y) < limit for y in of)
    for p in c.project.all("peak"):
        strong = p["role"] == "signal" and (p["snr"] or 0) >= 15 and not p["hint"]
        if strong and p["id"] not in linked and p["spectrum"] in begun and spectra[p["spectrum"]] in ("hmbc", "hsqc", "hmqc"):
            yield p["at"], near(p["at"][0], carbons, 0.5) and near(p["at"][1], protons, 0.03)


def named_by_carbon(c, said, known):
    """`4 at 117.3 ppm (protons at 7.31, 6.64, 2.86 and 2.66 ppm)`, for each carbon shift."""
    there = [at for at, has_atoms in loose_peaks(c) if has_atoms == known]
    rows = re.findall(r"(\d+) (?:at|bei) ([\d.]+) ppm \((?:protons?|Proton(?:en)?) (?:at|bei) (.*?) ppm\)", said)
    if not re.search(r"(?:more|weitere)$", said) and sum(int(n) for n, _, _ in rows) != len(there):
        return f"should be {len(there)}"
    for n, carbon, protons in rows:
        row = [at for at in there if abs(at[0] - float(carbon)) < 0.55]
        answer = first_wrong(equal(n, len(row)), c.compare_list(protons, [fixed(at[1]) for at in row]))
        if answer is not True:
            return answer
    return bool(rows) or "names none"


@rule(
    r"Strong cross-peaks belong to no atom of the list: (.*)\. A carbon may be missing, often a quaternary one\.",
    r"Starke Kreuzsignale gehören zu keinem Atom der Liste: (.*)\. Womöglich fehlt ein Kohlenstoff, oft ein quartärer\.",
)
def _(c, said):
    return named_by_carbon(c, said, known=False)


@rule(
    r"Strong cross-peaks fit atoms of the list, but no correlation was entered for them: (.*)\.",
    r"Starke Kreuzsignale passen zu Atomen der Liste, aber keine Korrelation ist dafür eingetragen: (.*)\.",
)
def _(c, said):
    return named_by_carbon(c, said, known=True)


@rule(
    r"If (one|\d+) correlations? may span 4 bonds, (at least )?(\d+) more structures? fits?(?:, and (another one) takes the first place|\. (The first place) stays the same( as far as was searched)?)?\.",
    r"D(?:arf|ürfen) (eine|\d+) Korrelation(?:en)? über 4 Bindungen gehen, pass(?:t|en) (mindestens )?(\d+) weitere Struktur(?:en)?(?:, und (eine andere) steht an erster Stelle|\. (Der erste Platz) bleibt derselbe(, soweit gesucht wurde)?)?\.",
)
def _(c, allowed, least, more, other, same, so_far):
    n = 1 if allowed in ("one", "eine") else int(allowed)
    own = c.project.run
    wider = [
        r
        for r in c.project.all("run")
        if r["state"] == "done" and r["settings"]["long_range"] == n and r["structures"] - own["structures"] == int(more)
    ]
    if not wider:
        return "no search with so many long-range couplings has so many more structures"
    run = wider[-1]
    first = [k["best"][0] for k in c.project.all("ranking") if k["run"] == run["id"] and k["best"]]
    stays = name_of(first[-1]) == name_of(next(b for b in c.best if b["rank"] == 1)) if first else None
    complete = run["outcome"] in ("solutions", "no_solution")
    return first_wrong(
        bool(least) != complete or f"the search ended with {run['outcome']}",
        not so_far or not complete or "that search was complete",
        (bool(other), bool(same)) == (stays is False, stays is True) or f"the first one stays: {stays}",
    )


@rule(
    r"The search is incomplete: .*\. (?:It found nothing until then, which says nothing|There may be more than the (\d+) structures? found)\.",
    r"Die Suche ist unvollständig: .*\. (?:Bis dahin fand sie nichts, und das besagt nichts|Vielleicht pass(?:t|en) mehr als die (\d+) gefundenen? Struktur(?:en)?)\.",
)
def _(c, n):
    run = c.project.run
    return (run["outcome"] != "solutions" and int(n or 0) == run["structures"]) or f"{run['outcome']}, {run['structures']}"


@rule(
    r"(\S+) with (\d) bonds can be searched only if it has double bonds, as in a sulfone or a nitro group\. The reading with single bonds alone was left out\.",
    r"(\S+) mit (\d) Bindungen lässt sich nur durchsuchen, wenn es Doppelbindungen hat, wie in einem Sulfon oder einer Nitrogruppe\. Die Lesart mit lauter Einfachbindungen blieb weg\.",
)
def _(c, label, bonds):
    # Something was left out, so the search cannot have been complete; and only S, N and P have so many bonds.
    named = [a for a in c.project.atoms if a["label"] == label and (a["element"], bonds) in {("S", "6"), ("N", "5"), ("P", "5")}]
    return (bool(named) and c.project.run["outcome"] != "solutions") or f"{label}, {c.project.run['outcome']}"


@rule(
    r"The app works this list out from the entries\. That something is not in it does not confirm anything\.",
    r"Diese Liste errechnet die App aus den Einträgen\. Dass etwas darin fehlt, bestätigt nichts\.",
    "checks",
)
def _(c):
    return True


# ------------------------------------------------------------------------------------------------------------------ the rival


@rule(r"([\d.]+) ppm mean deviation", r"([\d.]+) ppm mittlere Abweichung", "rival")
def _(c, mean):
    return near(mean, c.rival["mean_deviation"])


@rule(
    r"([\d.]+) ppm: the prediction is off by (\S+) ppm in the structure and by (\S+) ppm in the rival",
    r"([\d.]+) ppm: Die Vorhersage liegt in der Struktur um (\S+) ppm daneben, im Rivalen um (\S+) ppm",
    "rival",
)
def _(c, shift, here, there):
    ours, theirs = deviations(c), deviations(c, c.structures[name_of(c.rival)])
    at = [a["id"] for a in c.project.atoms if a["shift"] is not None and fixed(a["shift"]) == shift]
    fits = any(near(here, ours[i]) is True and near(there, theirs[i]) is True for i in at)
    return fits or f"should be {[(signed(ours[i]), signed(theirs[i])) for i in at]}"


@rule(
    r"\[(.*)\] (used|held back): (\d+) bonds in the structure, (\d+) in the rival",
    r"\[(.*)\] (verwendet|zurückgehalten): (\d+) Bindungen in der Struktur, (\d+) im Rivalen",
    "rival",
)
def _(c, name, status, here, there):
    links = [l for l in c.project.links if c.project.short(l) == name and STATUS[c.language][l["status"]] == status]
    found = [(c.structure.length(l), c.structures[name_of(c.rival)].length(l)) for l in links]
    return (int(here), int(there)) in found or f"should be {found}"


@rule(r"No correlation separates the two\.", r"Keine Korrelation trennt die beiden\.", "rival")
def _(c):
    theirs = c.structures[name_of(c.rival)]
    most = lambda l: (l["reach"] or [0, USUAL[l["kind"]]])[1]
    lengths = [(c.structure.length(l), theirs.length(l), most(l)) for l in c.project.links if l["status"] != "rejected"]
    return not any(a != b and max(a, b) > m for a, b, m in lengths) or "some do"


@rule(r"The shifts do not separate the two\.", r"Die Verschiebungen trennen die beiden nicht\.", "rival")
def _(c):
    return c.rival["tied"] or c.ranked["tied"]


# ------------------------------------------------------------------------------------------------------------------ the tables


@rule(
    r"In brackets: also fits other protons that lie in the same place\. \* Outside the range in which nine of ten measured shifts lie\. Proton shifts are those of the atom list, by which correlations are named here; the text for journals takes them from the 1H spectrum where a signal was analysed, a few hundredths beside\.",
    r"In Klammern: passt auch zu anderen Protonen an derselben Stelle\. \* Außerhalb des Bereichs, in dem neun von zehn gemessenen Verschiebungen liegen\. Die Protonenverschiebungen sind die der Atomliste, nach denen hier auch die Korrelationen heißen; der Text für Zeitschriften nimmt sie aus dem 1H-Spektrum, wo ein Signal ausgewertet ist, wenige Hundertstel daneben\.",
    "assignment",
)
def _(c):
    # That these are the shifts of the list is compared row by row; this is about how far the others may lie.
    for r in c.project.all("range"):
        inside = [s for a in c.project.atoms for s in a["proton_shifts"] if r["to"] <= s <= r["from"]]
        if r["multiplet"] and len(inside) == 1 and abs(r["multiplet"]["shift"] - inside[0]) > 0.05:
            return f"{r['multiplet']['shift']} and {inside[0]} are more than a few hundredths apart"


@rule(
    r"Bonds are counted between the nuclei in the structure of this report, on the shortest way where several atoms are possible\. An asterisk marks correlations that are longer there than usual \(HMBC 3, COSY 3\)\. The app chose the status unless somebody else is named\.",
    r"Bindungen sind zwischen den Kernen in der Struktur dieses Berichts gezählt, auf dem kürzesten Weg, wo mehrere Atome möglich sind\. Ein Stern kennzeichnet Korrelationen, die dort länger sind als üblich \(HMBC 3, COSY 3\)\. Den Status hat die App gewählt, wo niemand anders genannt ist\.",
    "correlations",
)
def _(c):
    return True


# ------------------------------------------------------------------------------------------------------- what went into the search


@rule(r"(.*) entered the molecular formula\.", r"Die Summenformel hat (.*) eingetragen\.", "inputs")
def _(c, who):
    origin = c.project.state["sample"]["formula_origin"]
    return equal(who, {"en": "A person", "de": "ein Mensch"}[c.language] if origin["from"] == "human" else origin.get("model"))


@rule(r"The molecular formula comes from (.*)\.", r"Die Summenformel stammt aus: (.*)\.", "inputs")
def _(c, by):
    return equal(by, c.project.state["sample"]["formula_origin"].get("by"))


@rule(
    r"Taken over from (.*), with hydrogens and hybridisation: (\d+) of (\d+) atoms\.",
    r"Aus (.*) übernommen, mit Wasserstoffen und Hybridisierung: (\d+) von (\d+) Atomen\.",
    "inputs",
)
def _(c, by, n, total):
    taken = [a for a in c.project.atoms if a["origin"] == {"from": "imported", "by": by}]
    return equal([n, total], [str(len(taken)), str(len(c.project.atoms))])


@rule(r"(\d+) correlations? comes? from the imported record\.", r"(\d+) Korrelation(?:en)? stamm(?:en|t) aus dem eingelesenen Datensatz\.", "inputs")
def _(c, n):
    return equal(n, sum(l["origin"]["from"] == "imported" for l in c.project.links))


def atoms_said(c, words, part):
    """`all 16 atoms` or `14 of the 16 atoms`: those whose value nobody decided."""
    numbers = [int(n) for n in re.findall(r"\d+", words)]
    left = [a for a in c.project.atoms if not decided(a[part]["origin"])]
    return numbers in ([len(left), len(c.project.atoms)], [len(left)] * (len(left) == len(c.project.atoms))) or f"should be {len(left)}"


def spread(c, words):
    """`C1–C4, C7, O1` as a set of labels."""
    out = set()
    for part in words.split(", "):
        m = re.fullmatch(r"([A-Z][a-z]?)(\d+)–\1(\d+)", part)
        out |= {f"{m[1]}{n}" for n in range(int(m[2]), int(m[3]) + 1)} if m else {part}
    return out


@rule(
    r"The app chose the number of hydrogens at (.*?) from the spectra and the formula(?:; it left them open at (.*))?\.",
    r"Die Zahl der Wasserstoffe an (.*?) hat die App aus Spektren und Summenformel bestimmt(?:; offen ließ sie (.*))?\.",
    "inputs",
)
def _(c, share, open_):
    left = {a["label"] for a in c.project.atoms if not decided(a["hydrogens"]["origin"]) and len(a["hydrogens"]["allowed"]) > 1}
    return first_wrong(atoms_said(c, share, "hydrogens"), (spread(c, open_) if open_ else set()) == left or f"open: {left}")


@rule(
    r"The app chose the hybridisation of (.*?) from shifts and formula\. (.*)\.",
    r"Die Hybridisierung von (.*?) hat die App aus Verschiebungen und Summenformel bestimmt\. (.*)\.",
    "inputs",
)
def _(c, share, kinds):
    said = {}
    for part in kinds.split("; "):
        kind, atoms = part.split(": ")
        said[frozenset(re.split(" or | oder ", kind))] = spread(c, atoms)
    real = {}
    for a in c.project.atoms:
        if not decided(a["hybrid"]["origin"]):
            real.setdefault(frozenset(a["hybrid"]["allowed"]), set()).add(a["label"])
    return first_wrong(atoms_said(c, share, "hybrid"), said == real or f"should be {real}")


@rule(
    r"The app read (\d+) HMBC and COSY correlations from the spectra and chose which to use: (\d+) used, (\d+) held back, (\d+) rejected\. (?:Nobody confirmed or changed any of these choices\.|Changed since: (\d+), confirmed: (\d+), as listed below; the other choices stand as the app made them\.)",
    r"Die App hat (\d+) HMBC- und COSY-Korrelationen aus den Spektren gelesen und ausgewählt: (\d+) verwendet, (\d+) zurückgehalten, (\d+) verworfen\. (?:Niemand hat eine dieser Entscheidungen bestätigt oder geändert\.|Seither geändert: (\d+), bestätigt: (\d+), siehe unten; die übrigen Entscheidungen stehen so, wie die App sie getroffen hat\.)",
    "inputs",
)
def _(c, total, used, held, rejected, changed, confirmed):
    was = {l["id"]: c.project.proposed["link"][l["id"]] for l in c.project.links if l["id"] in c.project.proposed["link"]}
    by = [l for l in c.project.links if l["id"] in was and decided(l["origin"])]
    alike = [l for l in by if same(c.project.state[l["id"]], was[l["id"]])]
    real = [len(was)] + [sum(w["status"] == s for w in was.values()) for s in ("used", "held", "rejected")] + [len(by) - len(alike), len(alike)]
    return [int(n or 0) for n in (total, used, held, rejected, changed, confirmed)] == real or f"should be {real}"


def same(now, was):
    reach = lambda l: l["reach"] or [min(USUAL[l["kind"]], 2 if l["kind"] == "hmbc" else 3), USUAL[l["kind"]]]
    return now["status"] == was["status"] and reach(now) == reach(was) and all(sorted(now[s]) == sorted(was[s]) for s in "ab")


@rule(r"Correlations that went into the search: (\d+) HMBC and (\d+) COSY\.", r"In die Suche eingegangene Korrelationen: (\d+) HMBC und (\d+) COSY\.", "inputs")
def _(c, hmbc, cosy):
    if not c.project.run:
        return "there was no search"
    return (int(hmbc), int(cosy)) == (len(c.used("hmbc")), len(c.used("cosy"))) or f"should be {len(c.used('hmbc'))} and {len(c.used('cosy'))}"


@rule(r"(\d+) correlations? proposed by the app: removed for good\.", r"(\d+) Korrelation(?:en)?, von der App vorgeschlagen: endgültig entfernt\.", "inputs")
def _(c, n):
    return equal(n, len(c.project.removed))


ROLES = {"solvent": "solvent", "impurity": "impurity", "artefact": "artefact", "unsure": "unsure"} | {
    "Lösungsmittel": "solvent", "Verunreinigung": "impurity", "Artefakt": "artefact", "unsicher": "unsure"
}  # fmt: skip


@rule(
    r"Lines of the 13C spectrum not counted as carbons of the substance: (.*)\.",
    r"Linien des 13C-Spektrums, die nicht als Kohlenstoffe der Substanz zählen: (.*)\.",
    "inputs",
)
def _(c, said):
    carbon = next(s["id"] for s in c.project.all("spectrum") if s["kind"] == "carbon")
    real = {}
    for p in c.project.all("peak"):
        if p["spectrum"] == carbon and p["role"] != "signal":
            real.setdefault(p["role"], set()).add(fixed(p["at"][0]))
    found = {ROLES[m[2]]: set(m[1].strip().split(", ")) for m in re.finditer(r"([\d., ]+) \((\w+)\)", said)}
    return found == real or f"should be {real}"


@rule(
    r"Structures with a double bond at a bridgehead were left out \(Bredt's rule\), as the app does unless told otherwise\.",
    r"Strukturen mit einer Doppelbindung am Brückenkopf blieben weg \(Bredtsche Regel\); das macht die App, solange niemand es ändert\.",
    "inputs",
)
def _(c):
    c.seen[("decision", "bredt on")] += 1
    return c.project.settings()["bredt"] and c.project.run is not None or "there was no search, or the rule was switched off"


@rule(
    r"No person and no AI entered, changed or confirmed anything else\.",
    r"Kein Mensch und keine KI hat sonst etwas eingetragen, geändert oder bestätigt\.",
    "inputs",
)
def _(c):
    return True  # what is missing is found by counting


@rule(
    r"Entered, changed or confirmed by a person or an AI:",
    r"Von einem Menschen oder einer KI eingetragen, geändert oder bestätigt:",
    "inputs",
)
def _(c):
    return True


# A line for each decision: what, by whom, why.
BY = {"en": r"\. decided by (.*?): (.*)", "de": r"\. entschieden von (.*?): (.*)"}


def decision(en, de):
    return rule(en + BY["en"], (de or en) + BY["de"], "inputs")


def signature(c, origin, basis, who, why):
    """Whether the line names the right one and the right reason."""
    given = basis["en"] if basis and basis["en"] == basis["de"] else ""
    given = re.sub(r"\s+", " ", given).strip() or {"en": "no reason given", "de": "ohne Begründung"}[c.language]
    return first_wrong(equal(who, c.who(origin)), equal(why, given))


def setting(c, key, who, why):
    c.seen[("decision", key)] += 1
    actor, reason = c.project.settings_by.get(key) or (c.project.run["origin"], None)
    return signature(c, actor, said_once(reason), who, why)


def said_once(reason):
    """A reason that stands in the record only, in the form of those the entries carry."""
    return {"en": reason or "", "de": reason or ""}


@decision(r"Bond between (.*) and (.*)", r"Bindung zwischen (.*) und (.*)")
def _(c, a, b, who, why):
    for bond in c.project.all("bond"):
        if (c.project.called(bond["a"]), c.project.called(bond["b"])) == (a, b):
            c.seen[("decision", "bond")] += 1
            return signature(c, bond["origin"], bond["basis"], who, why)
    return "no such bond"


@decision(
    r"(.*) (?:has|each have) (?:(exactly|at least|at most) )?(\w+) (\w+) neighbours?",
    r"(.*) (?:hat|haben jeweils) (?:(genau|mindestens|höchstens) )?(\w+) (\w+)-Nachbarn",
)
def _(c, atoms, how, n, of, who, why):
    counts = {"exactly": "exactly", "genau": "exactly", "at least": "at_least", "mindestens": "at_least", "at most": "at_most", "höchstens": "at_most"}
    numbers = {"no": 0, "keinen": 0, "one": 1, "einen": 1}
    for r in c.project.all("rule"):
        kind = r["of"].get("symbol") or r["of"].get("value") or {0: "Cq", 1: "CH"}.get(r["of"].get("count"), f"CH{r['of'].get('count')}")
        if atoms.replace(" and ", ", ").replace(" und ", ", ") == ", ".join(c.project.called(i) for i in r["atoms"]):
            c.seen[("decision", "rule")] += 1
            real = (r["count"], r["n"], kind)
            if (counts.get(how, "exactly"), numbers.get(n) if n in numbers else int(n), of) != real:
                return f"should be {real}"
            return signature(c, r["origin"], r["basis"], who, why)
    return "no such rule"


def atom_called(c, name):
    return next((a for a in c.project.atoms if c.project.called(a["id"]) == name), None)


def allowed(words):
    if re.match("no |keinen ", words):
        return [0]
    return [int(n) for n in re.findall(r"\d+", words)]


def compare_choice(c, name, part, read, now, was, who, why):
    atom = atom_called(c, name)
    if not atom or not decided(atom[part]["origin"]):
        return "nobody decided that"
    c.seen[("decision", part)] += 1
    old = c.project.proposed[part].get(atom["id"])
    if sorted(read(now)) != sorted(atom[part]["allowed"]):
        return f"should be {atom[part]['allowed']}"
    if old is None:
        ok = was is None
    elif sorted(old["allowed"]) == sorted(atom[part]["allowed"]):
        ok = was in ("the same", "dasselbe")
    else:
        ok = was and was not in ("the same", "dasselbe") and sorted(read(was)) == sorted(old["allowed"])
    return signature(c, atom[part]["origin"], atom[part]["basis"], who, why) if ok else f"the app had {old and old['allowed']}"


@decision(r"(.*?) carries (.*? hydrogens?)(?:; the app had chosen (.*?))?", r"(.*?) trägt (.*? Wasserstoffe?)(?:; die App hatte (.*?) gewählt)?")
def _(c, name, now, was, who, why):
    return compare_choice(c, name, "hydrogens", allowed, now, was, who, why)


@decision(r"(\S+(?: \([\d.]+\))?) has ((?:\d(?:, | or )?)+) bonds", r"(\S+(?: \([\d.]+\))?) hat ((?:\d(?:, | oder )?)+) Bindungen")
def _(c, name, now, who, why):
    atom = atom_called(c, name)
    if not atom or not atom["valence"] or not decided(atom["valence"]["origin"]):
        return "nobody decided that"
    c.seen[("decision", "valence")] += 1
    return first_wrong(equal(allowed(now), atom["valence"]["allowed"]), signature(c, atom["valence"]["origin"], atom["valence"]["basis"], who, why))


@decision(r"(.*?) carries the charge ([+-]\d)", r"(.*?) trägt die Ladung ([+-]\d)")
def _(c, name, charge, who, why):
    atom = atom_called(c, name)
    if not atom:
        return "no such atom"
    c.seen[("decision", "charge")] += 1
    return first_wrong(equal(int(charge), atom["charge"]), signature(c, atom["origin"], said_once(c.project.reasons.get(atom["id"])), who, why))


@decision(r"(.*?) is (sp\d?(?: or sp\d?)*)(?:; the app had chosen (.*?))?", r"(.*?) ist (sp\d?(?: oder sp\d?)*)(?:; die App hatte (.*?) gewählt)?")
def _(c, name, now, was, who, why):
    return compare_choice(c, name, "hybrid", lambda w: re.findall(r"sp\d?", w), now, was, who, why)


@decision(r"([\d.]+) ppm counts as (?:an? )?(\w+)", r"([\d.]+) ppm zählt als (\w+)")
def _(c, at, role, who, why):
    carbon = [s["id"] for s in c.project.all("spectrum") if s["kind"] == "carbon"]
    for p in c.project.all("peak"):
        if p["spectrum"] in carbon and fixed(p["at"][0]) == at and decided(p["origin"]):
            c.seen[("decision", "peak")] += 1
            return first_wrong(equal(ROLES.get(role, "signal"), p["role"]), signature(c, p["origin"], said_once(c.project.reasons.get(p["id"])), who, why))
    return "no such line"


@decision(
    r"(.*?): (added to the list of atoms|shift changed, was [\d.–]+|proton shifts removed|proton shifts set to [\d., ]+)(?:, (proton shifts removed|proton shifts set to [\d., ]+))?",
    r"(.*?): (zur Atomliste hinzugefügt|Verschiebung geändert, war [\d.–]+|Protonenverschiebungen entfernt|Protonenverschiebungen gesetzt auf [\d., ]+)(?:, (Protonenverschiebungen entfernt|Protonenverschiebungen gesetzt auf [\d., ]+))?",
)
def _(c, name, first, second, who, why):
    atom = atom_called(c, name)
    if not atom or not decided(atom["origin"]):
        return "nobody decided that"
    c.seen[("decision", "atom")] += 1
    was = c.project.proposed["atom"].get(atom["id"])
    said = " ".join(filter(None, (first, second)))
    real = (was is None, was is not None and was["shift"] != atom["shift"], was is not None and was["proton_shifts"] != atom["proton_shifts"])
    if (bool(re.search("added|hinzugefügt", said)), bool(re.search("shift changed|Verschiebung geändert", said)), "roton" in said) != real:
        return f"added, shift, protons: {real}"
    if real[1] and (old := re.search(r"wa[sr] ([\d.–]+)", said)[1]) != ("–" if was["shift"] is None else fixed(was["shift"])):
        return f"it was {was['shift']}, not {old}"
    if real[2] and re.findall(r"\d+\.\d+", said.split("roton")[-1]) != [fixed(s) for s in atom["proton_shifts"]]:
        return f"should be {atom['proton_shifts']}"
    return signature(c, atom["origin"], said_once(c.project.reasons.get(atom["id"])), who, why)


@decision(r"No rings of size (.*)", r"Keine Ringe der Größe (.*)")
def _(c, sizes, who, why):
    rings = ", ".join(map(str, c.project.settings()["forbidden_rings"]))
    return first_wrong(equal(sizes, rings), setting(c, "forbidden_rings", who, why))


@decision(r"Double bonds at bridgeheads allowed, against Bredt's rule", r"Doppelbindungen am Brückenkopf erlaubt, entgegen der Bredtschen Regel")
def _(c, who, why):
    answer = setting(c, "bredt", who, why)
    c.seen[("decision", "bredt off")] += 1
    return answer if not c.project.settings()["bredt"] else "the rule was applied"


@decision(
    r"(One|\d+) of the correlations used, whichever (?:it is|they are), may span 4 bonds",
    r"(Eine|\d+) der verwendeten Korrelationen, gleich welche, d(?:arf|ürfen) über 4 Bindungen gehen",
)
def _(c, n, who, why):
    n = 1 if n in ("One", "Eine") else int(n)
    return first_wrong(equal(n, c.project.settings()["long_range"]), setting(c, "long_range", who, why))


@decision(r"Lines added to the LSD input by hand: (.*?)(?: \(atom (.*)\))?", r"Von Hand ergänzte Zeilen der LSD-Eingabe: (.*?)(?: \(Atom (.*)\))?")
def _(c, lines, legend, who, why):
    order = sorted(c.project.atoms, key=lambda a: (a["element"] != "C", a["element"], int(re.sub(r"\D", "", a["label"]))))
    for n, name in re.findall(r"(\d+) (?:is|ist) ([^,]+)", legend or ""):
        if c.project.called(order[int(n) - 1]["id"]) != name:
            return f"atom {n} is {c.project.called(order[int(n) - 1]['id'])}"
    return first_wrong(equal(lines, one_line(c.project.settings()["extra_lsd"])), setting(c, "extra_lsd", who, why))


@decision(
    r"((?:HMBC|COSY|HSQC) .*?): (added without a cross-peak, )?(used|held back|rejected)(, as the app had chosen)?(?:; the app had it (used|held back|rejected))?(?:; (?:may span up to|spans) (\d+) bonds \(usual: (?:up to )?(\d)\))?(; assigned to other atoms than the app had)?",
    r"((?:HMBC|COSY|HSQC) .*?): (ohne Kreuzsignal hinzugefügt, )?(verwendet|zurückgehalten|verworfen)(, wie die App es gewählt hatte)?(?:; die App hatte sie (verwendet|zurückgehalten|verworfen))?(?:; (?:darf über bis zu|geht über) (\d+) Bindungen(?: gehen)? \(üblich: (?:bis )?(\d)\))?(; anderen Atomen zugeordnet als von der App)?",
)
def _(c, names, added, status, alike, was, reach, usual, moved, who, why):
    words = STATUS[c.language]
    fitting = []
    for l in (l for l in c.project.all("link") if decided(l["origin"])):
        old = c.project.proposed["link"].get(l["id"])
        longest = (l["reach"] or [0, USUAL[l["kind"]]])[1]
        real = (
            old is None and l["peak"] is None,
            words[l["status"]],
            old is not None and same(l, old),
            words[old["status"]] if old and old["status"] != l["status"] else None,
            str(longest) if longest != USUAL[l["kind"]] else None,
            old is not None and any(sorted(l[s]) != sorted(old[s]) for s in "ab"),
        )
        if real == (bool(added), status, bool(alike), was, reach, bool(moved)) and signature(c, l["origin"], l["basis"], who, why) is True:
            fitting.append(c.project.short(l))
    said = re.findall(r"(?:HMBC|COSY|HSQC) .*?(?=, (?:HMBC|COSY|HSQC) |$)", names)
    c.seen[("decision", "link")] += len(said)
    return sorted(said) == sorted(fitting) or f"should be {fitting}"


# ---------------------------------------------------------------------------------------------------------------- how it was found


@rule(
    r"LSD ([\d.]+): (?:(\d+) structures?, complete|(no structure fits))(?: \((.*)\))?(, basis of this report)?",
    r"LSD ([\d.]+): (?:(\d+) Struktur(?:en)?, vollständig|(keine Struktur passt))(?: \((.*)\))?(, Grundlage dieses Berichts)?",
    "method",
)
def _(c, version, n, none, more, basis):
    runs = c.project.all("run")
    c.seen["runs told"] += 1
    run = runs[c.seen["runs told"] - 1]
    said = {k: int(m[1]) for k, p in {"long": r"(\d+|one|eine) (?:correlations?|Korrelation(?:en)?) (?:could|durften?)", "removed": r"(\d+) (?:removed|durch die)"}.items() if (m := re.search(p, (more or "").replace("one ", "1 ").replace("eine ", "1 ")))}
    real = {"long": run["settings"]["long_range"], "removed": sum(r["count"] for r in run["removed"])}
    answers = [equal(version, run["engine_version"]), equal(n or 0, run["structures"]), run["outcome"] in ("solutions", "no_solution") or run["outcome"]]
    answers += [said == {k: v for k, v in real.items() if v} or f"should be {real}", bool(basis) == (run == c.project.run) or "wrong basis"]
    return first_wrong(*answers)


@rule(
    r"No database of known compounds was consulted in this project before the conclusion\.",
    r"Vor dem Schluss wurde in diesem Projekt keine Datenbank bekannter Verbindungen befragt\.",
    "method",
)
def _(c):
    return not c.project.all("lookup")


@rule(
    r"(\d+) steps? of the record by (.*), requests for proposals included",
    r"(\d+) Schritte? im Verlauf von (.*), angeforderte Vorschläge eingeschlossen",
    "method",
)
def _(c, n, who):
    by = [e for e in c.project.journal if e["kind"]["kind"] == "do" and e["actor"]["who"] != "app" and c.who(e["actor"]) == who]
    return equal(n, len(by))


@rule(r"No AI took part\.", r"Keine KI war beteiligt\.", "method")
def _(c):
    return not c.project.all("ai_run") and all(e["actor"]["who"] != "ai" for e in c.project.journal)


@rule(r"AI: (.*?), (.*?); instructions (.*?); (.*)", r"KI: (.*?), (.*?); Anweisungen (.*?); (.*)", "method")
def _(c, model, provider, strategy, state):
    return any((r["model"], r["provider"], r["strategy"]) == (model, provider, strategy) for r in c.project.all("ai_run"))


@rule(r"Measured in ([\w ]+?): (.*)\.", r"Gemessen in ([\w ]+?): (.*)\.", "method")
def _(c, solvent, list_):
    if solvent.replace(" ", "") != c.project.state["sample"]["solvent"]:
        return "another solvent"
    for s, words in zip(c.project.all("spectrum"), list_.split("; "), strict=True):
        mhz = s["axes"][-1]["mhz"]
        if f"{fixed(mhz, 0)} MHz" not in words or (s["pulse_sequence"] or "") not in words:
            return f"{s['label']}: {words}"


@rule(r"Programs: (.*)\.", r"Programme: (.*)\.", "method")
def _(c, list_):
    wanted = {f"LSD {r['engine_version']}" for r in c.project.all("run")} | {k["predictor"] for k in c.project.all("ranking") if c.structure}
    return all(w in list_ for w in wanted) or f"missing: {[w for w in wanted if w not in list_]}"


@rule(
    r"The candidates come from the search that follows every change, with a short time limit\. It is not kept in the record\.",
    r"Die Kandidaten stammen aus der Suche, die jeder Änderung folgt, mit kurzer Zeitgrenze\. Sie steht nicht im Verlauf\.",
    "method",
)
def _(c):
    return "InChIKey" in c.report_text and not c.structure or "there are no candidates, or they come from the record"
