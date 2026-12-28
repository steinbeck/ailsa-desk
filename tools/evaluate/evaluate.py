#!/usr/bin/env python3
"""Hold results of Ailsa-Desk against known structures.

    uv run --project python python tools/evaluate/evaluate.py KEYS.json CASE=RESULT [CASE=RESULT ...]
    uv run --project python python tools/evaluate/evaluate.py KEYS.json --folder RESULTS

RESULT is a project (`.ailsadesk`) or a list of candidates, best first: `.json` with a list of SMILES, `.csv` with a column
`smiles`, or any other text with one SMILES per line, further words ignored. In a folder, the part of the file name
before the first dot is the case: `T07.ailsadesk`, `T07.smi`.

KEYS.json: `{"T07": {"smiles": "..."}, ...}`. Further fields are ignored.

What it says for each case:

* **rank** of the right constitution. Compared is the first block of the standard InChIKey, so stereochemistry does not count and
  some tautomers are the same. Several stereoisomers of one constitution take up one rank.
* for a project also whether the declared conclusion is right, whether the search was complete, and **what is wrong with the atoms and
  correlations it was given**. For that the atoms of the project are laid onto the right structure so that as few correlations
  as possible contradict it. The arrangement is searched for by trial: a count of 0 proves that the entries allow the right
  structure as far as correlations and hydrogens go; a larger one is the fewest found, usually from three different starts, but not
  proven to be the least.

Nothing is written into the project. Exit status 0 if every case has a result, 1 otherwise; it says nothing about right or wrong.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import random
import sqlite3
import sys
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

from rdkit import Chem, RDLogger

RDLogger.DisableLog("rdApp.*")

# Bonds between the coupled nuclei if a correlation does not say otherwise.
REACH = {"hmbc": (2, 3), "cosy": (3, 3), "one_bond": (1, 1)}
WRONG_HYDROGENS = (
    3.0  # weight of an atom with the wrong number of hydrogens against one contradicted correlation
)


def constitution(smiles: object) -> str | None:
    """First block of the InChIKey, None if this is not a readable SMILES."""
    molecule = Chem.MolFromSmiles(smiles) if isinstance(smiles, str) and smiles.strip() else None
    if molecule is None:
        return None
    for atom in molecule.GetAtoms():
        atom.SetAtomMapNum(0)
    return Chem.MolToInchiKey(molecule)[:14] or None


@dataclass
class Verdict:
    case: str
    kind: str
    rank: int | None = None
    candidates: int = 0
    unreadable: int = 0
    conclusion: str | None = None  # right, wrong, none, or the kind of an open conclusion
    search: str | None = None
    problem: dict | None = None
    notes: list[str] = field(default_factory=list)


# --------------------------------------------------------------------------------------------------------------------
# Lists of candidates


def read_list(path: Path) -> list[str]:
    if path.suffix.lower() == ".json":
        content = json.loads(path.read_text(encoding="utf-8"))
        if isinstance(content, dict):
            content = content.get("ranking", content.get("candidates", []))
        return [entry.get("smiles", "") if isinstance(entry, dict) else entry for entry in content]
    if path.suffix.lower() == ".csv":
        with open(path, encoding="utf-8-sig", newline="") as handle:
            return [row.get("smiles") or "" for row in csv.DictReader(handle)]
    lines = path.read_text(encoding="utf-8-sig").splitlines()
    return [line.split()[0] for line in lines if line.strip() and not line.startswith("#")]


def rank_of(right: str, smiles: list[str]) -> tuple[int | None, int, int]:
    """Rank, number of ranks, number of unreadable entries. An unreadable entry takes up a rank."""
    seen: list[str | None] = []
    rank = None
    for entry in smiles:
        block = constitution(entry)
        if block is not None and block in seen:
            continue
        seen.append(block)
        if rank is None and block == right:
            rank = len(seen)
    return rank, len(seen), seen.count(None)


# --------------------------------------------------------------------------------------------------------------------
# Projects


class NotAProject(Exception):
    pass


def read_state(
    path: Path,
) -> tuple[dict[str, dict], dict[str, int], sqlite3.Connection]:
    """All entities as they stand at the end of the journal, and the step that touched each last."""
    connection = sqlite3.connect(f"{path.resolve().as_uri()}?mode=ro", uri=True)
    try:
        if connection.execute("PRAGMA application_id").fetchone()[0] != 0x4144534B:
            raise NotAProject(f"{path.name} is not an Ailsa-Desk project")
        entries = connection.execute("SELECT step, entry FROM journal ORDER BY step").fetchall()
    except sqlite3.DatabaseError as error:
        raise NotAProject(f"{path.name}: {error}") from error
    state: dict[str, dict] = {}
    touched: dict[str, int] = {}
    for step, text in entries:
        for change in json.loads(text)["changes"]:
            touched[change["id"]] = step
            if change["after"] is None:
                state.pop(change["id"], None)
            else:
                state[change["id"]] = change["after"]
    return state, touched, connection


def of_type(state: dict[str, dict], kind: str) -> list[dict]:
    return [entity for entity in state.values() if entity.get("type") == kind]


def found_by_engine(connection: sqlite3.Connection, run: str, right: str) -> bool | None:
    """Whether the right constitution is among all solutions kept beside the journal. None if that cannot be read."""
    row = connection.execute(
        "SELECT zstd FROM artefacts WHERE owner = ? AND name = 'candidates.json'",
        (run,),
    ).fetchone()
    try:
        from compression import zstd  # Python 3.14
    except ImportError:
        return None
    if row is None:
        return None
    orders = {1: Chem.BondType.SINGLE, 2: Chem.BondType.DOUBLE, 3: Chem.BondType.TRIPLE}
    for candidate in json.loads(zstd.decompress(row[0]))["candidates"]:
        graph = candidate["assignments"][0]
        molecule = Chem.RWMol()
        for node in graph["nodes"]:
            atom = Chem.Atom(node["element"])
            atom.SetFormalCharge(node["charge"])
            atom.SetNumExplicitHs(node["hydrogens"])
            atom.SetNoImplicit(True)
            molecule.AddAtom(atom)
        for first, second, order in graph["bonds"]:
            molecule.AddBond(first, second, orders[order])
        try:
            Chem.SanitizeMol(molecule)
        except Chem.MolSanitizeException, ValueError:
            continue
        if Chem.MolToInchiKey(molecule)[:14] == right:
            return True
    return False


def judge_project(case: str, path: Path, smiles: str) -> Verdict:
    right = constitution(smiles)
    state, touched, connection = read_state(path)
    verdict = Verdict(case, "project")

    def latest(items: list[dict]) -> dict | None:
        return max(items, key=lambda item: touched[item["id"]], default=None)

    run = latest([run for run in of_type(state, "run") if run["state"] == "done"])
    ranking = latest(of_type(state, "ranking"))
    if run:
        verdict.search = run["outcome"]
        if run.get("combinations_skipped"):
            verdict.notes.append(f"{run['combinations_skipped']} combinations not searched")
        if run.get("manual_input"):
            verdict.notes.append("input edited by hand")
    if ranking:
        best = [entry["smiles"] for entry in sorted(ranking["best"], key=lambda entry: entry["rank"])]
        verdict.rank, listed, verdict.unreadable = rank_of(right, best)
        verdict.candidates = max(ranking["total"], listed)
        if verdict.rank and any(e["tied"] for e in ranking["best"] if constitution(e["smiles"]) == right):
            verdict.notes.append("not separated from the first by the data")
    if verdict.rank is None and run:
        found = found_by_engine(connection, run["id"], right)
        if found:
            verdict.notes.append(
                "among the solutions, but " + ("ranked below those listed" if ranking else "not ranked")
            )
        elif found is False:
            verdict.notes.append("not among the solutions")

    conclusion = latest([c for c in of_type(state, "outcome") if not c["withdrawn"]])
    if conclusion is None:
        verdict.conclusion = "none"
    elif conclusion["kind"] == "proposal":
        verdict.conclusion = "right" if constitution(conclusion["smiles"]) == right else "wrong"
    else:
        verdict.conclusion = conclusion["kind"]
    verdict.problem = judge_problem(of_type(state, "atom"), of_type(state, "link"), smiles)
    connection.close()
    return verdict


# --------------------------------------------------------------------------------------------------------------------
# Atoms and correlations against the right structure


def judge_problem(
    atoms: list[dict], links: list[dict], smiles: str, seed: int = 1, rounds: int = 12
) -> dict | None:
    """Lays the atoms of the project onto the structure and counts what cannot be true."""
    if not atoms:
        return None
    molecule = Chem.MolFromSmiles(smiles)
    distance = Chem.GetDistanceMatrix(molecule).astype(int).tolist()
    target = [(atom.GetSymbol(), atom.GetTotalNumHs()) for atom in molecule.GetAtoms()]

    def count(pairs) -> Counter:
        return Counter(symbol for symbol, _ in pairs)

    result: dict = {}
    given = count((atom["element"], 0) for atom in atoms)
    if given != count(target):
        result["atoms"] = {
            e: [given[e], count(target)[e]]
            for e in sorted(given | count(target))
            if given[e] != count(target)[e]
        }

    # carbons by number of hydrogens, where the project has decided
    decided = Counter(
        a["hydrogens"]["allowed"][0]
        for a in atoms
        if a["element"] == "C" and len(a["hydrogens"]["allowed"]) == 1
    )
    result["carbons_by_hydrogens"] = {
        "given": {f"CH{n}": decided[n] for n in sorted(decided)},
        "right": {f"CH{n}": c for n, c in sorted(Counter(h for e, h in target if e == "C").items())},
        "open": sum(a["element"] == "C" and len(a["hydrogens"]["allowed"]) != 1 for a in atoms),
    }

    place: dict[str, int] = {}
    free: dict[str, list[int]] = {}
    for number, (element, _) in enumerate(target):
        free.setdefault(element, []).append(number)
    # Atoms beyond the number in the structure get no place; correlations to them count as contradicted.
    groups: dict[str, list[str | None]] = {}
    for atom in atoms:
        groups.setdefault(atom["element"], []).append(atom["id"])
    allowed = {atom["id"]: set(atom["hydrogens"]["allowed"]) for atom in atoms}
    for element, members in groups.items():
        members += [None] * (len(free.get(element, [])) - len(members))
        free.setdefault(element, [])
        free[element] += [-1] * (len(members) - len(free[element]))

    checked = [link for link in links if link["status"] == "used" and link["kind"] in ("hmbc", "cosy")]
    at: dict[str, list[dict]] = {}
    for link in checked:
        for name in {*link["a"], *link["b"]}:
            at.setdefault(name, []).append(link)

    def broken(link: dict) -> bool:
        low, high = link["reach"] or REACH[link["kind"]]
        steps = 1 if link["kind"] == "hmbc" else 2  # bonds to the hydrogens on top of those between the atoms
        for first in link["a"]:
            for second in link["b"]:
                p, q = place.get(first, -1), place.get(second, -1)
                seated = p >= 0 and q >= 0 and target[q][1] > 0 and (steps == 1 or target[p][1] > 0)
                if seated and low <= distance[p][q] + steps <= high:
                    return False
        return True

    def cost(names: list[str | None]) -> float:
        touched = {id(link): link for name in names if name for link in at.get(name, [])}
        wrong = sum(place[n] >= 0 and target[place[n]][1] not in allowed[n] for n in names if n)
        return sum(broken(link) for link in touched.values()) + WRONG_HYDROGENS * wrong

    generator = random.Random(seed)
    everyone = [name for members in groups.values() for name in members if name]
    movable = [element for element, members in groups.items() if len(members) > 1]
    best: tuple[float, dict[str, int]] | None = None
    ends: list[float] = []  # the best of each round
    for _ in range(rounds):
        seats: dict[str, list[int]] = {}
        for element, members in groups.items():
            # start with hydrogens in order, ties by chance
            order = sorted(
                range(len(members)),
                key=lambda i: (min(allowed.get(members[i], {9})), generator.random()),
            )
            spots = sorted(
                free[element],
                key=lambda p: (target[p][1] if p >= 0 else 9, generator.random()),
            )
            seat = [0] * len(members)
            for i, spot in zip(order, spots, strict=True):
                seat[i] = spot
            seats[element] = seat
            place.update({name: spot for name, spot in zip(members, seat, strict=True) if name})
        total = lowest = cost(everyone)
        if best is None or total < best[0]:
            best = (total, dict(place))
        steps = 1500 * len(everyone) if movable else 0
        for step in range(steps):
            if best[0] == 0:
                break
            heat = 2.0 * (1 - step / steps) ** 2 + 0.02
            element = generator.choices(movable, [len(groups[e]) for e in movable])[0]
            members, seat = groups[element], seats[element]
            i, j = generator.sample(range(len(members)), 2)
            pair = [members[i], members[j]]
            before = cost(pair)
            seat[i], seat[j] = seat[j], seat[i]
            place.update(
                {name: spot for name, spot in ((members[i], seat[i]), (members[j], seat[j])) if name}
            )
            change = cost(pair) - before
            if change > 0 and generator.random() >= math.exp(-change / heat):
                seat[i], seat[j] = seat[j], seat[i]
                place.update(
                    {name: spot for name, spot in ((members[i], seat[i]), (members[j], seat[j])) if name}
                )
                continue
            total += change
            lowest = min(lowest, total)
            if total < best[0] - 1e-9:
                best = (total, dict(place))
        ends.append(lowest)
        if best[0] == 0 or sum(end <= best[0] + 1e-9 for end in ends) == 3:
            break  # nothing left to improve, or found from three different starts
    place.clear()
    place.update(best[1])
    names = {atom["id"]: atom["label"] for atom in atoms}
    result["correlations_used"] = len(checked)
    result["contradicted"] = [
        {
            "id": link["id"],
            "kind": link["kind"],
            "from": [names.get(n, n) for n in link["a"]],
            "to": [names.get(n, n) for n in link["b"]],
            "bonds": min(
                (
                    distance[place[p]][place[q]] + (1 if link["kind"] == "hmbc" else 2)
                    for p in link["a"]
                    for q in link["b"]
                    if place.get(p, -1) >= 0 and place.get(q, -1) >= 0
                ),
                default=None,
            ),
        }
        for link in checked
        if broken(link)
    ]
    result["wrong_hydrogens"] = [
        {"atom": names[n], "given": sorted(allowed[n]), "right": target[place[n]][1]}
        for n in everyone
        if place[n] >= 0 and target[place[n]][1] not in allowed[n]
    ]
    return result


# --------------------------------------------------------------------------------------------------------------------
# Command line


def judge(case: str, path: Path, key: dict | str) -> Verdict:
    smiles = key if isinstance(key, str) else key["smiles"]
    if constitution(smiles) is None:
        raise SystemExit(f"{case}: the structure in the key cannot be read")
    if path.suffix.lower() == ".ailsadesk":
        return judge_project(case, path, smiles)
    rank, ranks, unreadable = rank_of(constitution(smiles), read_list(path))
    return Verdict(case, "list", rank, ranks, unreadable)


def line(verdict: Verdict) -> str:
    notes = list(verdict.notes)
    if verdict.unreadable:
        notes.append(f"{verdict.unreadable} unreadable")
    if problem := verdict.problem:
        if "atoms" in problem:
            notes.append(
                "atoms " + ", ".join(f"{e} {g} instead of {r}" for e, (g, r) in problem["atoms"].items())
            )
        if problem["wrong_hydrogens"]:
            notes.append(f"{len(problem['wrong_hydrogens'])} atoms with wrong H")
        notes.append(
            f"{len(problem['contradicted'])} of {problem['correlations_used']} correlations contradicted"
        )
    rank = f"{verdict.rank} of {verdict.candidates}" if verdict.rank else f"- of {verdict.candidates}"
    return f"{verdict.case:6} {rank:>12}  {verdict.conclusion or '-':10} {verdict.search or '-':17} {'; '.join(notes)}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Hold results of Ailsa-Desk against known structures.")
    parser.add_argument("keys", type=Path)
    parser.add_argument("results", nargs="*", metavar="CASE=RESULT")
    parser.add_argument(
        "--folder",
        type=Path,
        help="take every file in this folder, named after its case",
    )
    parser.add_argument("--json", type=Path, help="write everything that was found out to this file")
    args = parser.parse_args(argv)
    keys = json.loads(args.keys.read_text(encoding="utf-8"))
    todo = []
    for text in args.results:
        case, separator, path = text.partition("=")
        if not separator:
            parser.error(f"expected CASE=RESULT, got {text!r}")
        todo.append((case, Path(path)))
    if args.folder:
        todo += [
            (p.name.split(".")[0], p)
            for p in sorted(args.folder.iterdir())
            if p.is_file() and p.name[0] != "."
        ]
    if not todo:
        parser.error("nothing to evaluate")

    verdicts, failed = [], 0
    print(f"{'case':6} {'rank':>12}  {'conclusion':10} {'search':17} remarks")
    for case, path in todo:
        if case not in keys:
            print(f"{case:6} no key")
            failed += 1
            continue
        try:
            verdicts.append(judge(case, path, keys[case]))
            print(line(verdicts[-1]), flush=True)
        except (NotAProject, OSError, ValueError, KeyError) as error:
            print(f"{case:6} cannot be read: {error}")
            failed += 1
    first = sum(verdict.rank == 1 for verdict in verdicts)
    listed = sum(verdict.rank is not None for verdict in verdicts)
    print(
        f"\n{first} of {len(todo)} on rank 1, {listed} listed at all"
        + (f", {failed} without result" if failed else "")
    )
    if args.json:
        args.json.write_text(
            json.dumps([vars(v) for v in verdicts], indent=1, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
