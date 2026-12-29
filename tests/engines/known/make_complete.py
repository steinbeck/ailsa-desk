"""Small problems with their complete answer, worked out without LSD and without any code of the application.

    python make_complete.py <surge> [first number for the dice] [problems per formula] > complete.txt

The formulas have several equal O, N, S or halogen atoms: that is where LSD takes atoms for one another. Surge lists every
isomer of a formula. A random one is taken as the truth, its atoms are numbered at random, and random entries are made about
them, most of them true: correlations, also of OH and NH protons and with a proton on either of two atoms, rules, bonds,
fragments with atoms that are given, equivalent atoms, a tolerance for long couplings. The answer holds every isomer that can be
numbered in such a way that all entries are true. All numberings are tried, one by one.

`truth` is there if all entries are true of the numbering they were made from; the search has to list this numbering as well.

In every other problem the carbons have shifts, equivalent ones the same. Isomers that fit only if carbons with different shifts
are equivalent stand under `maybe`: no entry excludes them, and nobody misses them.

The format is that of known.txt, with four more kinds of lines: `bond a b`, `rule ... atoms 1,2`, `answer`, one for each
isomer: element and hydrogens of its atoms, then the bonds, and `maybe`, the same. A fragment may have more than two atoms and, as a fourth part of
an atom, the number of the atom it is.
"""

import itertools
import random
import subprocess
import sys

from rdkit import Chem, RDLogger

RDLogger.DisableLog("rdApp.*")

FORMULAS = [
    "C3H8O3", "C3H6O3", "C2H6O2", "C3H8O2", "C4H10O2", "C4H8O2", "C3H8N2", "C2H8N2", "C3H6N2", "C2H7N3", "C3H8S2", "C2H6S3",
    "C2H4Cl2", "C3H5Cl3", "C3H6Cl2", "C2HF5", "C2H3F3", "C3H6F2O", "C3H6O2S", "C2H6N2O2", "C2H4N2O2", "C3H7NO2", "C2H4O3", "C3H4O3",
    "C2H4Br2", "C3H5ClO2", "C5H12O3", "C4H10O3", "C4H8O3", "C3H7NO3", "C4H10S2", "C3H8N2O",
]
# How far an answer may go before the numbering of the atoms becomes too much to try.
MOST_NUMBERINGS = 2000


class Isomer:
    def __init__(self, smiles):
        mol = Chem.MolFromSmiles(smiles)
        Chem.Kekulize(mol, clearAromaticFlags=True)
        self.atoms = [(a.GetSymbol(), a.GetTotalNumHs()) for a in mol.GetAtoms()]
        self.bonds = [(b.GetBeginAtomIdx(), b.GetEndAtomIdx(), int(b.GetBondTypeAsDouble())) for b in mol.GetBonds()]
        n = len(self.atoms)
        self.order = {}
        self.near = [[] for _ in range(n)]
        for a, b, o in self.bonds:
            self.order[a, b] = self.order[b, a] = o
            self.near[a].append(b)
            self.near[b].append(a)
        self.hybrid = [max(1, 3 - sum(self.order[i, j] - 1 for j in self.near[i])) for i in range(n)]
        self.far = [self.distances(i) for i in range(n)]
        # The skeleton with hydrogens is what counts: other places of the double bonds are the same structure.
        plain = Chem.RWMol()
        for element, h in self.atoms:
            atom = Chem.Atom(element)
            atom.SetNoImplicit(True)
            atom.SetNumExplicitHs(h)
            plain.AddAtom(atom)
        for a, b, _ in self.bonds:
            plain.AddBond(a, b, Chem.BondType.SINGLE)
        self.key = Chem.MolToSmiles(plain, allHsExplicit=True)
        self.symmetries = self.automorphisms()

    def distances(self, start):
        far = {start: 0}
        queue = [start]
        for at in queue:
            for to in self.near[at]:
                if to not in far:
                    far[to] = far[at] + 1
                    queue.append(to)
        return [far[i] for i in range(len(self.atoms))]

    def automorphisms(self):
        """Every way to put the skeleton onto itself."""
        n = len(self.atoms)
        found = []

        def go(image):
            i = len(image)
            if i == n:
                found.append(tuple(image))
                return
            for to in range(n):
                if to not in image and self.atoms[to] == self.atoms[i] and all(
                    (j in self.near[i]) == (image[j] in self.near[to]) for j in range(i)
                ):
                    go([*image, to])

        go([])
        return found

    def kind(self, i):
        return (*self.atoms[i], self.hybrid[i])


def satisfies(isomer, place, entries):
    """Whether everything is true if atom i of the problem is atom place[i] of the isomer."""
    far, near = isomer.far, isomer.near
    long = 0
    for kind, *entry in entries:
        if kind in ("hmbc", "cosy"):
            first, second, own = entry
            outside, usual = (1, (2, 3)) if kind == "hmbc" else (2, (3, 3))
            low, high = own or usual
            lengths = [
                far[place[a]][place[b]] + outside for a in first for b in second
                if a != b and isomer.atoms[place[b]][1] and (kind == "hmbc" or isomer.atoms[place[a]][1])
            ]
            if any(low <= x <= high for x in lengths):
                continue
            if own or not any(low <= x <= 4 for x in lengths):
                return False
            long += 1
        elif kind == "bond":
            if place[entry[1]] not in near[place[entry[0]]]:
                return False
        elif kind == "rule":
            count, k, atoms, of = entry
            what, value = of
            for a in atoms:
                around = near[place[a]]
                if what == "atoms":
                    found = sum(place[j] in around for j in value)
                elif what == "element":
                    found = sum(isomer.atoms[j][0] == value for j in around)
                elif what == "hybrid":
                    found = sum(isomer.hybrid[j] == value for j in around)
                else:
                    found = sum(isomer.atoms[j] == ("C", value) for j in around)
                if not {"exactly": found == k, "atleast": found >= k, "atmost": found <= k}[count]:
                    return False
        elif kind == "fragment":
            need, atoms, bonds = entry
            if there(isomer, place, atoms, bonds) != (need == "required"):
                return False
        elif kind == "class":
            # Each of them can take the place of each other one.
            first, *others = (place[i] for i in entry[0])
            if any(all(image[first] != other for image in isomer.symmetries) for other in others):
                return False
    tolerance = next((n for kind, *rest in entries if kind == "tolerance" for n in rest), 0)
    return long <= tolerance


def there(isomer, place, atoms, bonds):
    def go(image):
        i = len(image)
        if i == len(atoms):
            return True
        element, hybrid, h, given = atoms[i]
        for to in range(len(isomer.atoms)):
            if to in image or given is not None and place[given] != to:
                continue
            if element not in ("*", isomer.atoms[to][0]) or hybrid not in (None, isomer.hybrid[to]) or h not in (None, isomer.atoms[to][1]):
                continue
            if all(
                isomer.order.get((image[a if b == i else b], to)) in ((o,) if o else (1, 2, 3))
                for a, b, o in bonds if max(a, b) == i
            ) and go([*image, to]):
                return True
        return False

    return go([])


def numberings(isomer, wanted):
    """Every way to give the atoms of the problem a place in the isomer, as far as element, hydrogens and hybridisation go."""
    kinds = sorted(set(wanted))
    places = {k: [i for i in range(len(isomer.atoms)) if isomer.kind(i) == k] for k in kinds}
    slots = {k: [i for i, w in enumerate(wanted) if w == k] for k in kinds}
    if any(len(places[k]) != len(slots[k]) for k in kinds):
        return
    for choice in itertools.product(*(itertools.permutations(places[k]) for k in kinds)):
        place = [0] * len(wanted)
        for k, order in zip(kinds, choice):
            for slot, to in zip(slots[k], order):
                place[slot] = to
        yield place


def entries_about(rnd, truth, place):
    """Random entries; `place` is the true numbering."""
    n = len(place)
    others = [i for i in range(n) if truth.kind(place[i])[0] != "C"]
    protons = [i for i in range(n) if truth.kind(place[i])[1]]
    carbons = [i for i in range(n) if truth.kind(place[i])[0] == "C"]
    near = lambda i: [j for j in range(n) if place[j] in truth.near[place[i]]]
    entries = []
    if rnd.random() < 0.2:
        entries.append(("tolerance", 1))
    for _ in range(rnd.randrange(0, 4)):
        kind = rnd.choice(["hmbc", "hmbc", "cosy"])
        first = sorted(rnd.sample(carbons if kind == "hmbc" else protons, min(rnd.choice([1, 1, 2]), len(carbons if kind == "hmbc" else protons))))
        second = sorted(rnd.sample(protons, min(rnd.choice([1, 2, 2, 3]), len(protons))))
        if not any(a != b for a in first for b in second):
            continue
        own = rnd.choice([None, None, None, (2, 4) if kind == "hmbc" else (3, 4)])
        entries.append((kind, first, second, own))
    for _ in range(rnd.choice([0, 1, 1, 2])):
        atom = rnd.choice(others if rnd.random() < 0.7 else range(n))
        what = rnd.choice(["atoms", "atoms", "element", "hybrid", "carbon"])
        value = {
            "atoms": sorted(rnd.sample([i for i in range(n) if i != atom], rnd.choice([1, 2]))),
            "element": rnd.choice([truth.atoms[place[i]][0] for i in range(n)]),
            "hybrid": rnd.choice([2, 3]),
            "carbon": rnd.randrange(0, 4),
        }[what]
        around = near(atom)
        k = {
            "atoms": lambda: sum(i in around for i in value),
            "element": lambda: sum(truth.atoms[place[i]][0] == value for i in around),
            "hybrid": lambda: sum(truth.hybrid[place[i]] == value for i in around),
            "carbon": lambda: sum(truth.atoms[place[i]] == ("C", value) for i in around),
        }[what]()
        if rnd.random() < 0.1:
            k = rnd.randrange(0, 3)
        entries.append(("rule", rnd.choice(["exactly", "exactly", "atleast", "atmost"]), k, [atom], (what, value)))
    if rnd.random() < 0.15:
        a = rnd.choice(others)
        entries.append(("bond", a, rnd.choice(near(a))))
    if rnd.random() < 0.45:
        chain = [rnd.choice(others)]
        length = rnd.choice([2, 3])
        while len(chain) < length:
            more = [j for j in near(chain[-1]) if j not in chain]
            if not more:
                break
            chain.append(rnd.choice(more))
        if len(chain) > 1:
            atoms = []
            for i in chain:
                (element, h), y = truth.atoms[place[i]], truth.hybrid[place[i]]
                given = i if rnd.random() < 0.5 else None
                atoms.append((
                    element if given is not None or rnd.random() < 0.8 else "*", y if rnd.random() < 0.3 else None,
                    h if rnd.random() < 0.4 else None, given,
                ))
            bonds = [(i, i + 1, rnd.choice([0, 0, truth.order[place[a], place[b]]])) for i, (a, b) in enumerate(zip(chain, chain[1:]))]
            entries.append(("fragment", rnd.choice(["required", "required", "forbidden"]), atoms, bonds))
    if rnd.random() < 0.35:
        orbits = {}
        for i in range(n):
            orbits.setdefault(min(image[place[i]] for image in truth.symmetries), []).append(i)
        lots = [atoms for atoms in orbits.values() if len(atoms) > 1]
        lots.sort(key=lambda atoms: atoms[0] not in others)
        for atoms in lots[: rnd.choice([1, 1, 2])]:
            entries.append(("class", atoms))
    return entries


def listed(values):
    return ",".join(map(str, values))


def written(entries):
    for kind, *entry in entries:
        if kind in ("hmbc", "cosy"):
            first, second, own = entry
            yield f"{kind} {listed(first)} {listed(second)}" + (f" {own[0]} {own[1]}" if own else "")
        elif kind == "tolerance":
            yield "tolerance 1 4"
        elif kind == "bond":
            yield f"bond {entry[0]} {entry[1]}"
        elif kind == "rule":
            count, k, atoms, (what, value) = entry
            yield f"rule {count} {k} {listed(atoms)} {what} {listed(value) if what == 'atoms' else value}"
        elif kind == "fragment":
            need, atoms, bonds = entry
            dash = lambda x: "-" if x is None else x
            yield " ".join([f"fragment {need}", *(":".join(str(dash(x)) for x in a) for a in atoms), *(f"{a}-{b}:{o}" for a, b, o in bonds)])


def main():
    surge = sys.argv[1]
    seed, per_formula = (int(a) for a in (*sys.argv[2:4], *["20261228", "40"][len(sys.argv) - 2 :]))
    print("# written by make_complete.py")
    rnd = random.Random(seed)
    total = 0
    for formula in FORMULAS:
        lines = subprocess.run([surge, "-S", formula], capture_output=True, text=True, check=True).stdout.split()
        isomers = {i.key: i for i in map(Isomer, lines)}
        every = [isomers[k] for k in sorted(isomers)]
        made = 0
        while made < per_formula:
            truth = rnd.choice(every)
            n = len(truth.atoms)
            place = list(range(n))
            rnd.shuffle(place)
            wanted = [truth.kind(p) for p in place]
            if sum(1 for _ in itertools.islice(numberings(truth, wanted), MOST_NUMBERINGS + 1)) > MOST_NUMBERINGS:
                continue
            entries = entries_about(rnd, truth, place)
            if not entries:
                continue
            classes = {i: k for k, (_, atoms) in enumerate(e for e in entries if e[0] == "class") for i in atoms}
            orbit = [min(image[p] for image in truth.symmetries) for p in place]
            shift = [10 + 7 * orbit[i] if made % 2 and wanted[i][0] == "C" else None for i in range(n)]

            def sensible(isomer, p):
                pairs = itertools.combinations([i for i in range(n) if shift[i] is not None], 2)
                return not any(shift[a] != shift[b] and any(image[p[a]] == p[b] for image in isomer.symmetries) for a, b in pairs)

            answer, maybe = [], []
            for i in every:
                fitting = [p for p in numberings(i, wanted) if satisfies(i, p, entries)]
                if fitting:
                    (answer if any(sensible(i, p) for p in fitting) else maybe).append(i)
            print(f"case {formula} {made}")
            for i, (element, h, y) in enumerate(wanted):
                print(f"atom {element} - 0 {y} {h} {'-' if shift[i] is None else shift[i]} {classes.get(i, '-')}")
            print(f"hydrogens {sum(h for _, h, _ in wanted)}")
            for line in written(entries):
                print(line)
            if satisfies(truth, place, entries):
                here = {p: i for i, p in enumerate(place)}
                pairs = sorted((*sorted((here[a], here[b])), o) for a, b, o in truth.bonds)
                print("truth", ",".join(str(h) for _, h, _ in wanted), *(f"{a}-{b}:{o}" for a, b, o in pairs))
            for word, i in [("answer", i) for i in answer] + [("maybe", i) for i in maybe]:
                print(word, ",".join(f"{e}{h}" for e, h in i.atoms), *(f"{a}-{b}:{o}" for a, b, o in i.bonds))
            made += 1
            total += 1
        print(f"{formula}: {len(every)} isomers", file=sys.stderr)
    print(f"{total} problems", file=sys.stderr)


if __name__ == "__main__":
    main()
