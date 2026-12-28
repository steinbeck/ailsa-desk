"""Tests every solution against every condition of its problem, with RDKit and nothing of the application.

    python check_known.py known.txt solutions.txt

known.txt comes from make_known.py, solutions.txt from the test `known_structures_are_among_their_own_solutions` with
AILSA_DESK_KNOWN_OUT set: `ended case outcome` for each problem and one line per solution, `case candidate hydrogens bonds`.
"""

import sys
from collections import defaultdict

from rdkit import Chem, RDLogger

from make_known import all_cycles, orbits

RDLogger.DisableLog("rdApp.*")


def numbers(text):
    return [int(n) for n in text.split(",")]


def read_problems(path):
    problems = []
    for line in open(path):
        key, *fields = line.split()
        if key == "case":
            problems.append(defaultdict(list, name=f"{fields[0]} ({fields[1]})"))
        else:
            problems[-1][key].append(fields)
    return problems


def molecule(problem, hydrogens, bonds, orders=True):
    """The solution as RDKit sees it. Without `orders` only the skeleton: other places of double bonds are the same."""
    mol = Chem.RWMol()
    for (element, _, charge, *_), h in zip(problem["atom"], hydrogens):
        atom = Chem.Atom(element)
        atom.SetFormalCharge(int(charge))
        atom.SetNoImplicit(True)
        atom.SetNumExplicitHs(h)
        mol.AddAtom(atom)
    for a, b, order in bonds:
        mol.AddBond(a, b, Chem.BondType.values[order if orders else 1])
    mol = mol.GetMol()
    mol.UpdatePropertyCache(strict=False)
    return mol


def skeleton(problem, hydrogens, bonds):
    mol = molecule(problem, hydrogens, bonds, orders=False)
    return Chem.MolToSmiles(mol, canonical=True, allHsExplicit=True)


def parse(hydrogens, bonds):
    pairs = [b.split(":") for b in bonds]
    return numbers(hydrogens), [(*map(int, pair.split("-")), int(order)) for pair, order in pairs]


def violations(problem, hydrogens, bonds):
    """Everything the solution does not satisfy."""
    mol = molecule(problem, hydrogens, bonds)
    wrong = []
    n = mol.GetNumAtoms()
    if len(problem["atom"]) != n or sum(hydrogens) != int(problem["hydrogens"][0][0]):
        wrong.append("formula")
    if len(Chem.GetMolFrags(mol)) != 1:
        wrong.append("not connected")
    hybrid = []
    for i, (element, valence, charge, hybrids, counts, _, _) in enumerate(problem["atom"]):
        orders = [o for a, b, o in bonds if i in (a, b)]
        pi = sum(o - 1 for o in orders)
        hybrid.append(max(1, 3 - pi))
        if hydrogens[i] not in numbers(counts) or hybrid[i] not in numbers(hybrids):
            wrong.append(f"atom {i}: H{hydrogens[i]} sp{hybrid[i]}")
        usual = Chem.GetPeriodicTable().GetDefaultValence(element)
        shift = int(charge) if element in ("N", "P", "O", "S") else -abs(int(charge))
        if sum(orders) + hydrogens[i] != (int(valence) if valence != "-" else usual) + shift:
            wrong.append(f"atom {i}: valence {sum(orders) + hydrogens[i]}")
    far = Chem.GetDistanceMatrix(mol)
    long = 0
    allowed, reach = map(int, problem["tolerance"][0]) if problem["tolerance"] else (0, 0)
    for kind, usual, outside in (("hmbc", (2, 3), 1), ("cosy", (3, 3), 2)):
        for a, b, *own in problem[kind]:
            low, high = map(int, own) if own else usual
            lengths = [
                far[i][j] + outside for i in numbers(a) for j in numbers(b)
                if i != j and hydrogens[j] and (kind == "hmbc" or hydrogens[i])
            ]
            if any(low <= d <= high for d in lengths):
                continue
            if allowed and not own and any(low <= d <= reach for d in lengths):
                long += 1
            else:
                wrong.append(f"{kind} {a} {b}: {sorted(set(lengths))}")
    if long > allowed:
        wrong.append(f"{long} long correlations")
    orbit = orbits(mol) if any(fields[6] != "-" for fields in problem["atom"]) else None
    classes = defaultdict(set)
    for i, fields in enumerate(problem["atom"]):
        if fields[6] != "-":
            classes[fields[6]].add(orbit[i])
    wrong += [f"class {c} is not equivalent" for c, found in classes.items() if len(found) > 1]
    near = {i: [x.GetIdx() for x in mol.GetAtomWithIdx(i).GetNeighbors()] for i in range(n)}
    symbol = [fields[0] for fields in problem["atom"]]
    for count, k, atom, kind, what in problem["rule"]:
        fits = {
            "element": lambda j: symbol[j] == what,
            "hybrid": lambda j: hybrid[j] == int(what),
            "carbon": lambda j: symbol[j] == "C" and hydrogens[j] == int(what),
        }[kind]
        found = sum(map(fits, near[int(atom)]))
        if not {"exactly": found == int(k), "atleast": found >= int(k), "atmost": found <= int(k)}[count]:
            wrong.append(f"rule {count} {k} at {atom}: {found}")
    if problem["ring"]:
        sizes = {len(c) for c in all_cycles(mol)}
        wrong += [f"ring of {size}" for (size,) in problem["ring"] if int(size) in sizes]
    for need, first, second, bond in problem["fragment"]:
        def fits(i, text):
            element, y, h = text.split(":")
            return symbol[i] == element and y in ("-", str(hybrid[i])) and h in ("-", str(hydrogens[i]))
        order = int(bond.split(":")[1])
        there = any(
            o == order and (fits(a, first) and fits(b, second) or fits(b, first) and fits(a, second))
            for a, b, o in bonds
        )
        if there != (need == "required"):
            wrong.append(f"fragment {need} {first} {second}")
    return wrong


def main():
    problems = read_problems(sys.argv[1])
    answers = [parse(p["truth"][0][0], p["truth"][0][1:]) for p in problems]
    for problem, (hydrogens, bonds) in zip(problems, answers):
        wrong = violations(problem, hydrogens, bonds)
        assert not wrong, f"{problem['name']}: the known structure violates its own problem: {wrong}"
    found = defaultdict(dict)
    outcomes = {}
    checked = failed = 0
    for line in open(sys.argv[2]):
        case, candidate, hydrogens, *bonds = line.split()
        if case == "ended":
            outcomes[int(candidate)] = hydrogens
            continue
        case = int(case)
        hydrogens, bonds = parse(hydrogens, bonds)
        checked += 1
        wrong = violations(problems[case], hydrogens, bonds)
        if wrong:
            failed += 1
            print(f"{problems[case]['name']}, candidate {candidate}: {'; '.join(wrong)}")
        # Assignments of one candidate are one constitution, different candidates are different ones.
        key = skeleton(problems[case], hydrogens, bonds)
        if found[case].setdefault(key, candidate) != candidate:
            failed += 1
            print(f"{problems[case]['name']}: candidates {candidate} and {found[case][key]} are the same structure")
    complete = 0
    for case, (problem, (hydrogens, bonds)) in enumerate(zip(problems, answers)):
        if outcomes[case] in ("SolutionLimit", "TimeLimit"):
            continue
        complete += 1
        if skeleton(problem, hydrogens, bonds) not in found[case]:
            failed += 1
            print(f"{problem['name']}: the known structure is missing")
    print(f"{len(problems)} problems, {complete} searched to the end, {checked} solutions checked, {failed} wrong")
    return failed > 0 or complete < 300


if __name__ == "__main__":
    sys.exit(main())
