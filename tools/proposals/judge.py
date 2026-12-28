"""Compares what `run.py` got out of the core with the known structures.

    python judge.py <output of run.py> <keys.json> [--markdown table.md] [--details] [--only T01 T03] [--half development|test]

Needs RDKit, shiftpred and `ailsa_desk_chem`: put the site-packages of the chemistry service on PYTHONPATH.
The keys are an object from case to `smiles` and, if the deposit has an assignment, `carbons` with `atom` (number in the SMILES, from 1)
and `delta_c`. Cases with an odd number, and those that begin with D, are for development; the even ones are looked at only in sums.

Which carbon a proposed atom is, nobody tells. The assignment found here is the kindest one: among all that agree with the shifts it
is the one with the fewest contradictions. What still contradicts is an error of the proposal, not of the assignment.

Per case:
  hydrogens    carbons with the right number as the only one / with the right one among several / without it
  hybrid       carbons whose hybridisation excludes the right one
  long         used correlations that span more bonds than they may (HMBC more than three, COSY more than neighbours)
  short        held correlations that would have been allowed
  foreign      proposed carbons that fit no carbon of the structure
  fits         the right structure satisfies everything that was imposed; by an assignment made here, which can be too kind or too
               strict, or with --exact by the check of the core (exact.py)
  found        the right structure is among the candidates (of at most 200 that are listed)
"""

import argparse
import json
import math
import random
from pathlib import Path

import numpy as np
from ailsa_desk_chem.c13 import known_solvent, predictor
from rdkit import Chem
from rdkit.Chem import inchi
from shiftpred.graph import HeavyGraph

NOWHERE = 40.0  # cost of a carbon that is none of the structure
WRONG_H, WRONG_HYBRID, WRONG_LINK = 7.0, 7.0, 7.0


def linear_sum_assignment(cost):
    """Cheapest assignment of every row to a column of its own (as SciPy's function of this name; rows <= columns)."""
    cost = np.asarray(cost, float)
    n, m = cost.shape
    if n > m:
        columns, rows = linear_sum_assignment(cost.T)
        order = np.argsort(rows)
        return rows[order], columns[order]
    u, v, owner = np.zeros(n + 1), np.zeros(m + 1), np.zeros(m + 1, int)
    for i in range(1, n + 1):
        owner[0], j0 = i, 0
        least, way, seen = np.full(m + 1, np.inf), np.zeros(m + 1, int), np.zeros(m + 1, bool)
        while True:
            seen[j0] = True
            i0 = owner[j0]
            free = ~seen[1:]
            now = cost[i0 - 1] - u[i0] - v[1:]
            better = free & (now < least[1:])
            least[1:][better], way[1:][better] = now[better], j0
            j1 = 1 + int(np.argmin(np.where(free, least[1:], np.inf)))
            delta = least[j1]
            u[owner[seen]] += delta
            v[seen] -= delta
            least[~seen] -= delta
            j0 = j1
            if owner[j0] == 0:
                break
        while j0:
            owner[j0] = owner[way[j0]]
            j0 = way[j0]
    pairs = sorted((owner[j] - 1, j - 1) for j in range(1, m + 1) if owner[j])
    return np.array([p[0] for p in pairs], int), np.array([p[1] for p in pairs], int)


class Truth:
    def __init__(self, key, solvent):
        mol = Chem.MolFromSmiles(key["smiles"])
        self.mol = mol
        self.key = inchi.MolToInchiKey(mol)[:14]
        kekule = Chem.Mol(mol)
        Chem.Kekulize(kekule, clearAromaticFlags=True)
        atoms = list(mol.GetAtoms())
        self.element = [a.GetSymbol() for a in atoms]
        self.h = [a.GetTotalNumHs() for a in atoms]
        # number of double bonds as LSD counts: 0 sp3, 1 sp2, 2 or a triple bond sp
        order = [sum({Chem.BondType.DOUBLE: 1, Chem.BondType.TRIPLE: 2}.get(b.GetBondType(), 0) for b in a.GetBonds())
                 for a in kekule.GetAtoms()]
        self.hybrid = [{0: "sp3", 1: "sp2"}.get(n, "sp") for n in order]
        self.distance = Chem.GetDistanceMatrix(mol).astype(int)
        rank = list(Chem.CanonicalRankAtoms(mol, breakTies=False))
        self.same = [[j for j in range(len(atoms)) if rank[j] == rank[i]] for i in range(len(atoms))]
        self.carbons = [i for i, e in enumerate(self.element) if e == "C"]
        predicted = next(iter(predictor().predict([HeavyGraph.from_rdkit(mol)], known_solvent(solvent or "") or None)))
        self.shift = {i: predicted[i][0] for i in self.carbons}
        self.width = {i: max(1.5, min(4.0, 1.5 * predicted[i][1])) for i in self.carbons}
        for c in key.get("carbons") or []:
            if c.get("delta_c") is not None and c["atom"] - 1 in self.shift:
                self.shift[c["atom"] - 1], self.width[c["atom"] - 1] = c["delta_c"], 0.6

    def near(self, i, j, most, least=1):
        """Whether an atom equivalent to i lies within `most` bonds of one equivalent to j."""
        return any(least <= self.distance[a][b] <= most for a in self.same[i] for b in self.same[j] if a != b)


def link_holds(truth, link, place):
    """None if the link concerns atoms that are not placed."""
    pairs = [(place.get(a), place.get(b)) for a in link["a"] for b in link["b"] if a != b]
    if any(p is None or q is None for p, q in pairs) or not pairs:
        return None
    if link["kind"] == "cosy":
        return any(truth.near(p, q, 1) for p, q in pairs)
    # the proton is one bond from its carbon, so three bonds are two between the heavy atoms
    return any(truth.near(p, q, 2) for p, q in pairs)


def assign(truth, atoms, links):
    """Index of the structure's atom for each proposed carbon (None: none), and the cost."""
    carbons = [a for a in atoms if a["element"] == "C" and a["shift"] is not None]
    n, m = len(carbons), len(truth.carbons)
    single = np.full((n, m + n), NOWHERE)
    for i, a in enumerate(carbons):
        for j, c in enumerate(truth.carbons):
            off = min(abs(a["shift"] - truth.shift[c]) / truth.width[c], 9.0) ** 2
            off = min(off, NOWHERE * 1.5)
            single[i, j] = (off + WRONG_H * (truth.h[c] not in a["hydrogens"]["allowed"])
                            + WRONG_HYBRID * (truth.hybrid[c] not in a["hybrid"]["allowed"]))
    used = [l for l in links if l["status"] == "used" and l["kind"] != "one_bond"]
    ids = [a["id"] for a in carbons]

    def place_of(column):
        return {x: truth.carbons[c] for x, c in zip(ids, column) if c < m}

    def broken(column):
        place = place_of(column)
        return [link_holds(truth, l, place) is False for l in used]

    def cost(column):
        return sum(single[i, c] for i, c in enumerate(column)) + WRONG_LINK * sum(broken(column))

    rows, start = linear_sum_assignment(single)
    best = list(start)
    best_cost = cost(best)
    chance = random.Random(1)
    for attempt in range(12):
        now = list(best if attempt < 6 else start)
        now_cost = cost(now)
        heat = 12.0
        for _ in range(4000 if n > 1 and used else 0):
            heat *= 0.9985
            i = chance.randrange(n)
            c = chance.randrange(m)
            if single[i, c] > NOWHERE:
                continue
            new = list(now)
            if c in now:
                j = now.index(c)
                if i == j:
                    continue
                new[j] = now[i]
                if single[j, new[j]] > NOWHERE:
                    continue
            new[i] = c
            new_cost = cost(new)
            if new_cost < now_cost or chance.random() < math.exp((now_cost - new_cost) / max(heat, 0.05)):
                now, now_cost = new, new_cost
                if now_cost < best_cost - 1e-9:
                    best, best_cost = list(now), now_cost
    return carbons, {x: (truth.carbons[c] if c < m else None) for x, c in zip(ids, best)}


def judge(out, key):
    r = dict(case=out["case"], formula=out["formula"])
    r["steps"] = [s["text"] for s in out["steps"] if s["refused"]]
    if out.get("failed"):
        r["note"] = out["failed"]
        return r
    truth = Truth(key, out.get("solvent"))
    atoms, links = out.get("atom", []), out.get("link", [])
    search = out.get("search") or {}
    r["outcome"], r["structures"] = search.get("outcome") or "refused", search.get("structures")
    r["carbons"] = len(truth.carbons)
    if not atoms:
        r["note"] = "nothing proposed"
        return r
    carbons, place = assign(truth, atoms, links)
    kinds = dict(right=[], open=[], wrong=[])
    hybrid, foreign = [], []
    for a in carbons:
        c = place[a["id"]]
        if c is None:
            foreign.append(f"{a['shift']:.1f}")
            continue
        allowed = a["hydrogens"]["allowed"]
        kind = "wrong" if truth.h[c] not in allowed else "right" if len(allowed) == 1 else "open"
        kinds[kind].append(f"{a['shift']:.1f}: {allowed} is {truth.h[c]} ({a['hydrogens']['basis']['en']})")
        if truth.hybrid[c] not in a["hybrid"]["allowed"]:
            hybrid.append(f"{a['shift']:.1f}: {a['hybrid']['allowed']} is {truth.hybrid[c]}")
    name = {a["id"]: a for a in atoms}
    peaks = {p["id"]: p for p in out.get("peak", [])}
    r.update({f"h_{k}": len(v) for k, v in kinds.items()}, hybrid_wrong=len(hybrid), foreign=len(foreign))
    counts = dict(hmbc_used=0, hmbc_long=0, cosy_used=0, cosy_long=0, hmbc_held=0, hmbc_short=0, cosy_held=0, cosy_short=0)
    long, short, table = [], [], []
    for l in links:
        if l["kind"] == "one_bond" or l["status"] == "rejected":
            continue
        holds = link_holds(truth, l, {k: v for k, v in place.items() if v is not None})
        counts[f"{l['kind']}_{l['status']}"] += 1
        pairs = [(place.get(p), place.get(q)) for p in l["a"] for q in l["b"] if p != q]
        far = [truth.distance[a][b] for p, q in pairs if p is not None and q is not None for a in truth.same[p] for b in truth.same[q] if a != b]
        peak = peaks.get(l["peak"]) or {}
        table.append(dict(
            case=out["case"], kind=l["kind"], status=l["status"], bonds=int(min(far)) + (2 if l["kind"] == "cosy" else 1) if far else None,
            snr=peak.get("snr"), hint=(peak.get("hint") or {}).get("en"), basis=l["basis"]["en"], at=peak.get("at"),
            c=[name[x]["shift"] for x in l["a"]], h=[name[x]["shift"] for x in l["b"]], hh=[name[x]["hydrogens"]["allowed"] for x in l["b"]]))
        if holds is None:
            continue
        at = (peaks.get(l["peak"]) or {}).get("at") or []
        shown = (f"{l['kind']} {' or '.join(str(name[x]['shift']) for x in l['a'])} / {' or '.join(str(name[x]['shift']) for x in l['b'])}"
                 f" at {', '.join(f'{v:.2f}' for v in at)} ({l['basis']['en']})")
        if l["status"] == "used" and not holds:
            counts[f"{l['kind']}_long"] += 1
            distance = min(truth.distance[a][b] for p in l["a"] for q in l["b"] if place.get(p) is not None and place.get(q) is not None
                           for a in truth.same[place[p]] for b in truth.same[place[q]]) + (2 if l["kind"] == "cosy" else 1)
            long.append(f"{shown}: {distance} bonds")
        if l["status"] == "held" and holds:
            counts[f"{l['kind']}_short"] += 1
            short.append(shown)
    r.update(counts)
    others = []
    for element in sorted({e for e in truth.element if e != "C"}):
        mine = [a for a in atoms if a["element"] == element]
        real = [(truth.h[i], truth.hybrid[i]) for i, e in enumerate(truth.element) if e == element]
        ok = np.array([[0.0 if h in a["hydrogens"]["allowed"] and y in a["hybrid"]["allowed"] else 1.0 for h, y in real] for a in mine])
        if len(mine) != len(real) or (len(mine) and ok[linear_sum_assignment(ok)].sum() > 0):
            others.append(element)
    r["others_wrong"] = len(others)
    r["missing"] = len(truth.carbons) - (len([a for a in atoms if a["element"] == "C"]) - len(foreign))
    r["fits"] = not (kinds["wrong"] or hybrid or long or foreign or others or r["missing"])
    listed = out.get("candidates")
    listed = listed.get("items", []) if isinstance(listed, dict) else []
    ranks = [x["rank"] for x in listed if x["key"][:14] == truth.key]
    r["found"] = bool(ranks)
    r["rank"] = min(ranks) if ranks else None
    r["table"] = table
    r["details"] = dict(wrong=kinds["wrong"], open=kinds["open"], hybrid=hybrid, foreign=foreign, others=others, long=long, short=short)
    return r


def main():
    p = argparse.ArgumentParser()
    p.add_argument("out", type=Path)
    p.add_argument("keys", type=Path)
    p.add_argument("--markdown", type=Path)
    p.add_argument("--details", action="store_true")
    p.add_argument("--only", nargs="*")
    p.add_argument("--exact", type=Path, help="verdicts of exact.py, used for the column `fits`")
    p.add_argument("--table", type=Path, help="write every correlation with its real length, for looking at rules")
    p.add_argument("--half", choices=("development", "test"))
    a = p.parse_args()
    rows, keys = [], json.load(open(a.keys))
    for f in sorted(a.out.glob("*.json")):
        case = f.stem
        half = "development" if case[0] == "D" or int(case[1:]) % 2 else "test"
        if case in keys and (not a.only or case in a.only) and a.half in (None, half):
            rows.append(judge(json.load(open(f)), keys[case]))
    if a.exact:
        verdicts = json.loads(a.exact.read_text())
        for r in rows:
            r["fits"] = verdicts.get(r["case"], {}).get("verdict") == "fits"
    head = "| case | C | H right / open / wrong | hybrid wrong | foreign, missing | HMBC used, too long | held, short | COSY used, too long | held, short | outcome | structures | fits | found |"
    lines = [head, "|---" * head.count(" | ") + "|---|"]
    for r in rows:
        if "h_right" not in r:
            lines.append(f"| {r['case']} | {r.get('carbons', '')} | {r.get('note')}: {'; '.join(r['steps'])[:200]} |")
            continue
        lines.append(
            f"| {r['case']} | {r['carbons']} | {r['h_right']} / {r['h_open']} / {r['h_wrong']} | {r['hybrid_wrong']} | {r['foreign']}, {r['missing']} |"
            f" {r['hmbc_used']}, {r['hmbc_long']} | {r['hmbc_held']}, {r['hmbc_short']} | {r['cosy_used']}, {r['cosy_long']} |"
            f" {r['cosy_held']}, {r['cosy_short']} | {r['outcome']} | {r['structures']} | {'yes' if r['fits'] else 'no'} |"
            f" {('rank ' + str(r['rank'])) if r['found'] else 'no'} |")
    good = [r for r in rows if "h_right" in r]
    if good:
        total = lambda k: sum(r[k] for r in good)
        lines.append(f"| all {len(rows)} | {total('carbons')} | {total('h_right')} / {total('h_open')} / {total('h_wrong')} | {total('hybrid_wrong')} |"
                     f" {total('foreign')}, {total('missing')} | {total('hmbc_used')}, {total('hmbc_long')} | {total('hmbc_held')}, {total('hmbc_short')} |"
                     f" {total('cosy_used')}, {total('cosy_long')} | {total('cosy_held')}, {total('cosy_short')} | | | {total('fits')} | {total('found')} |")
    print("\n".join(lines))
    if a.table:
        a.table.write_text(json.dumps([t for r in rows for t in r.get("table", [])]))
    if a.markdown:
        a.markdown.write_text("\n".join(lines) + "\n")
    if a.details:
        for r in rows:
            print(f"\n== {r['case']} {r['formula']}")
            for s in r["steps"]:
                print("   refused:", s)
            for k, v in (r.get("details") or {}).items():
                for x in v:
                    print(f"   {k}: {x}")


if __name__ == "__main__":
    main()
