"""Tests for evaluate.py, with structures and projects made up here.

uv run --project python python -m unittest discover -s tools/evaluate
"""

import contextlib
import csv
import io
import json
import sqlite3
import sys
import tempfile
import unittest
from compression import zstd
from pathlib import Path

from rdkit import Chem

sys.path.insert(0, str(Path(__file__).resolve().parent))
import evaluate

# 4-ethylanisole; the atoms are numbered as in the SMILES
RIGHT = "CCc1ccc(OC)cc1"
HYDROGENS = [3, 2, 0, 1, 1, 0, 0, 3, 1, 1]
ELEMENTS = "CCCCCCOCCC"
WRONG = ["CCOc1ccc(C)cc1", "CCc1cccc(OC)c1", "CC(C)Oc1ccccc1"]
HMBC = [
    (2, 0),
    (2, 1),
    (3, 1),
    (9, 1),
    (5, 7),
    (5, 3),
    (5, 9),
    (2, 4),
    (2, 8),
    (1, 3),
    (1, 9),
    (3, 9),
    (4, 8),
]
COSY = [(0, 1), (3, 4), (8, 9)]


def atom(number: int, hydrogens: list[int] | None = None) -> dict:
    own = [HYDROGENS[number]] if hydrogens is None else hydrogens
    return {
        "type": "atom",
        "id": f"a{number}",
        "label": f"{ELEMENTS[number]}{number}",
        "element": ELEMENTS[number],
        "hydrogens": {"allowed": own},
    }


def link(
    number: int,
    kind: str,
    first: list[int],
    second: list[int],
    status: str = "used",
    reach=None,
) -> dict:
    names = [[f"a{n}" for n in side] for side in (first, second)]
    return {
        "type": "link",
        "id": f"l{number}",
        "kind": kind,
        "a": names[0],
        "b": names[1],
        "status": status,
        "reach": reach,
    }


def problem() -> list[dict]:
    links = [link(i, "hmbc", [a], [b]) for i, (a, b) in enumerate(HMBC)]
    return (
        [atom(n) for n in range(10)]
        + links
        + [link(50 + i, "cosy", [a], [b]) for i, (a, b) in enumerate(COSY)]
    )


def ranking(smiles: list[str], total: int | None = None, tied: tuple[int, ...] = ()) -> dict:
    best = [{"rank": i, "smiles": s, "tied": i in tied} for i, s in enumerate(smiles, 1)]
    return {
        "type": "ranking",
        "id": "k1",
        "run": "r1",
        "best": best,
        "total": total or len(smiles),
    }


RUN = {
    "type": "run",
    "id": "r1",
    "state": "done",
    "outcome": "solutions",
    "combinations_skipped": 0,
    "manual_input": False,
}


class Fixture(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def project(self, *steps: list[dict | str], name: str = "T01.ailsadesk") -> Path:
        """Each step lists entities to set, or ids to remove."""
        path = self.folder / name
        with contextlib.closing(sqlite3.connect(path)) as connection:
            connection.executescript(
                "PRAGMA application_id = 0x4144534b;"
                "CREATE TABLE journal (step INTEGER PRIMARY KEY, at TEXT, command TEXT, entry TEXT);"
                "CREATE TABLE artefacts (owner TEXT, name TEXT, media TEXT, zstd BLOB);"
            )
            for number, step in enumerate(steps, 1):
                changes = [
                    {"id": e, "after": None} if isinstance(e, str) else {"id": e["id"], "after": e}
                    for e in step
                ]
                connection.execute(
                    "INSERT INTO journal VALUES (?, '', '', ?)",
                    (number, json.dumps({"changes": changes})),
                )
            connection.commit()
        return path

    def judge(self, *steps) -> evaluate.Verdict:
        return evaluate.judge("T01", self.project(*steps), {"smiles": RIGHT})


class ListTest(Fixture):
    def rank(self, name: str, text: str):
        path = self.folder / name
        path.write_text(text, encoding="utf-8")
        verdict = evaluate.judge("T01", path, {"smiles": RIGHT})
        return verdict.rank, verdict.candidates, verdict.unreadable

    def test_other_notation_is_the_same_structure(self):
        self.assertEqual(self.rank("a.smi", f"{WRONG[0]}\nO(C)c1ccc(cc1)CC first\n"), (2, 2, 0))

    def test_absent_and_empty(self):
        self.assertEqual(self.rank("a.smi", "\n".join(WRONG)), (None, 3, 0))
        self.assertEqual(self.rank("b.smi", "\n"), (None, 0, 0))

    def test_unreadable_entries_take_up_a_rank_and_duplicates_do_not(self):
        self.assertEqual(
            self.rank("a.smi", f"{WRONG[0]}\nnonsense((\n{WRONG[0]}\n{RIGHT}"),
            (3, 3, 1),
        )

    def test_stereoisomers_share_a_rank(self):
        key = {"smiles": "C[C@H](O)CC"}
        path = self.folder / "s.smi"
        path.write_text("F/C=C/F\nF/C=C\\F\nC[C@@H](O)CC\n")
        self.assertEqual(evaluate.judge("T01", path, key).rank, 2)

    def test_json_and_csv(self):
        self.assertEqual(self.rank("a.json", json.dumps([WRONG[0], {"smiles": RIGHT}])), (2, 2, 0))
        self.assertEqual(self.rank("b.json", json.dumps({"ranking": [RIGHT]})), (1, 1, 0))
        self.assertEqual(self.rank("c.csv", f"rank,smiles\n1,{WRONG[1]}\n2,{RIGHT}\n"), (2, 2, 0))


class ProjectTest(Fixture):
    def test_rank_conclusion_and_search(self):
        proposal = {
            "type": "outcome",
            "id": "o1",
            "kind": "proposal",
            "smiles": WRONG[0],
            "withdrawn": False,
        }
        verdict = self.judge(problem(), [RUN], [ranking([WRONG[0], RIGHT], 7, tied=(2,))], [proposal])
        self.assertEqual(
            (verdict.rank, verdict.candidates, verdict.search, verdict.conclusion),
            (2, 7, "solutions", "wrong"),
        )
        self.assertIn("not separated from the first by the data", verdict.notes)

    def test_later_steps_count(self):
        first = {
            "type": "outcome",
            "id": "o1",
            "kind": "proposal",
            "smiles": WRONG[0],
            "withdrawn": False,
        }
        second = {
            "type": "outcome",
            "id": "o2",
            "kind": "proposal",
            "smiles": RIGHT,
            "withdrawn": False,
        }
        self.assertEqual(self.judge([first], [second]).conclusion, "right")

    def test_withdrawn_and_open_conclusions(self):
        taken_back = {
            "type": "outcome",
            "id": "o1",
            "kind": "proposal",
            "smiles": RIGHT,
            "withdrawn": True,
        }
        self.assertEqual(self.judge([taken_back]).conclusion, "none")

    def test_an_open_conclusion_is_not_a_wrong_one(self):
        undecided = {
            "type": "outcome",
            "id": "o1",
            "kind": "undecided",
            "smiles": None,
            "withdrawn": False,
        }
        self.assertEqual(self.judge([undecided]).conclusion, "undecided")

    def test_why_the_right_structure_is_not_listed(self):
        def solutions(smiles: str) -> bytes:
            molecule = Chem.MolFromSmiles(smiles)
            Chem.Kekulize(molecule, clearAromaticFlags=True)
            nodes = [
                {"element": a.GetSymbol(), "hydrogens": a.GetTotalNumHs(), "charge": 0}
                for a in molecule.GetAtoms()
            ]
            bonds = [
                [b.GetBeginAtomIdx(), b.GetEndAtomIdx(), int(b.GetBondTypeAsDouble())]
                for b in molecule.GetBonds()
            ]
            candidate = {"assignments": [{"nodes": nodes, "bonds": bonds}]}
            return zstd.compress(json.dumps({"candidates": [candidate]}).encode())

        for steps, stored, remark in (
            ([[RUN], [ranking(WRONG, 40)]], RIGHT, "among the solutions, but ranked below those listed"),
            ([[RUN]], RIGHT, "among the solutions, but not ranked"),
            ([[RUN], [ranking(WRONG, 40)]], WRONG[0], "not among the solutions"),
        ):
            with self.subTest(remark):
                path = self.project(*steps, name=f"{remark}.ailsadesk")
                with contextlib.closing(sqlite3.connect(path)) as connection:
                    row = ("r1", "candidates.json", "application/json", solutions(stored))
                    connection.execute("INSERT INTO artefacts VALUES (?, ?, ?, ?)", row)
                    connection.commit()
                verdict = evaluate.judge("T01", path, {"smiles": RIGHT})
                self.assertIsNone(verdict.rank)
                self.assertIn(remark, verdict.notes)

    def test_removed_entities_are_gone(self):
        self.assertIsNone(self.judge([ranking([RIGHT])], ["k1"]).rank)

    def test_other_files_are_refused(self):
        path = self.folder / "x.ailsadesk"
        path.write_text("not a database, but long enough to be looked at by the library that opens it" * 20)
        with self.assertRaises(evaluate.NotAProject):
            evaluate.judge("T01", path, {"smiles": RIGHT})
        other = self.folder / "y.ailsadesk"
        with contextlib.closing(sqlite3.connect(other)) as connection:
            connection.execute("CREATE TABLE journal (step, entry)")
        with self.assertRaises(evaluate.NotAProject):
            evaluate.judge("T01", other, {"smiles": RIGHT})

    def test_the_project_is_not_changed(self):
        path = self.project(problem())
        before = path.read_bytes()
        evaluate.judge("T01", path, {"smiles": RIGHT})
        self.assertEqual(path.read_bytes(), before)
        self.assertEqual([p.name for p in self.folder.iterdir()], [path.name])


class ProblemTest(unittest.TestCase):
    def check(self, entities: list[dict]) -> dict:
        kinds = [[e for e in entities if e["type"] == kind] for kind in ("atom", "link")]
        return evaluate.judge_problem(*kinds, RIGHT)

    def test_a_right_problem_has_nothing_to_complain_about(self):
        found = self.check(problem())
        self.assertEqual((found["contradicted"], found["wrong_hydrogens"]), ([], []))
        self.assertEqual(found["correlations_used"], len(HMBC) + len(COSY))
        self.assertNotIn("atoms", found)

    def test_a_correlation_over_too_many_bonds_is_found(self):
        found = self.check([*problem(), link(90, "hmbc", [0], [7])])  # both ends of the molecule
        self.assertEqual([c["id"] for c in found["contradicted"]], ["l90"])
        self.assertEqual(found["contradicted"][0]["bonds"], 8)

    def test_correlations_not_used_do_not_matter(self):
        for status in ("held", "rejected"):
            self.assertEqual(
                self.check([*problem(), link(90, "hmbc", [0], [7], status)])["contradicted"],
                [],
            )

    def test_a_wider_reach_and_alternatives_are_honoured(self):
        self.assertEqual(
            self.check([*problem(), link(90, "hmbc", [0], [7], reach=[2, 8])])["contradicted"],
            [],
        )
        self.assertEqual(self.check([*problem(), link(90, "hmbc", [0, 5], [7])])["contradicted"], [])

    def test_wrong_hydrogens_and_missing_atoms(self):
        entities = problem()
        entities[1] = atom(1, [1])  # the CH2 taken for a CH
        found = self.check(entities)
        self.assertEqual(
            [(w["atom"], w["given"], w["right"]) for w in found["wrong_hydrogens"]],
            [("C1", [1], 2)],
        )
        self.assertEqual(found["carbons_by_hydrogens"]["given"], {"CH0": 2, "CH1": 5, "CH3": 2})
        found = self.check(
            [e for e in problem() if e["id"] != "a9" and "a9" not in (*e.get("a", []), *e.get("b", []))]
        )
        self.assertEqual(found["atoms"], {"C": [8, 9]})
        self.assertEqual(found["contradicted"], [])

    def test_atoms_too_many_get_no_place(self):
        extra = {**atom(0), "id": "a77", "label": "C77"}
        found = self.check([*problem(), extra, {**link(91, "hmbc", [2], [0]), "b": ["a77"]}])
        self.assertEqual(found["atoms"], {"C": [10, 9]})
        self.assertLessEqual(len(found["contradicted"]), 1)

    def test_a_correlation_to_an_atom_without_hydrogen_is_contradicted(self):
        entities = problem()
        entities.append(link(92, "hmbc", [3], [6]))  # to the oxygen
        self.assertEqual([c["id"] for c in self.check(entities)["contradicted"]], ["l92"])

    def test_the_same_answer_every_time(self):
        entities = [*problem(), link(90, "hmbc", [0], [7]), link(93, "cosy", [0], [7])]
        self.assertEqual(self.check(entities), self.check(entities))


class ExerciseTest(unittest.TestCase):
    """The worked exercises in testdata/exercises as problems: real correlations, known answer."""

    def problem(self, name: str) -> tuple[list[dict], list[dict], str]:
        root = Path(__file__).resolve().parents[2]
        datasets = json.loads((root / "testdata/manifest.json").read_text(encoding="utf-8"))["datasets"]
        exercise = next(dataset["exercise"] for dataset in datasets if dataset["id"] == name)
        molecule = Chem.MolFromSmiles(exercise["smiles"])
        atoms = [
            {
                "id": f"a{a.GetAtomMapNum()}",
                "label": f"{a.GetSymbol()}{a.GetAtomMapNum()}",
                "element": a.GetSymbol(),
                "hydrogens": {"allowed": [a.GetTotalNumHs()]},
            }
            for a in molecule.GetAtoms()
        ]
        links = []
        with open(root / exercise["folder"] / "correlations.csv", encoding="utf-8", newline="") as handle:
            for row in csv.DictReader(handle):
                # geminal and allylic COSY peaks are no statements about neighbours
                if (
                    row["experiment"] == "HMBC"
                    or row["experiment"] == "COSY"
                    and row["bonds"] not in ("2", "4")
                ):
                    ends = [[int(n) for n in row[key].split()] for key in ("atom_f1", "atom_f2")]
                    links.append(link(len(links), row["experiment"].lower(), *ends))
        return atoms, links, Chem.MolToSmiles(molecule)

    def test_equivalent_carbons(self):
        self.assertEqual(
            evaluate.judge_problem(*self.problem("exercise-anethole"))["contradicted"],
            [],
        )

    def test_the_one_published_correlation_that_cannot_be_and_planted_ones(self):
        atoms, links, smiles = self.problem("exercise-galanthamine")
        found = evaluate.judge_problem(atoms, links, smiles)["contradicted"]
        self.assertEqual(
            [(c["kind"], c["from"], c["to"], c["bonds"]) for c in found],
            [("cosy", ["C10"], ["C15"], 9)],
        )
        planted = [link(900, "hmbc", [12], [15]), link(901, "hmbc", [8], [17])]
        found = evaluate.judge_problem(atoms, links + planted, smiles)["contradicted"]
        self.assertEqual({c["id"] for c in found} & {"l900", "l901"}, {"l900", "l901"})
        self.assertEqual(len(found), 3)


class CommandLineTest(Fixture):
    def run_script(self, *arguments: str) -> tuple[int, str]:
        keys = self.folder / "keys.json"
        keys.write_text(json.dumps({"T01": {"smiles": RIGHT}, "T02": WRONG[0]}))
        text = io.StringIO()
        with contextlib.redirect_stdout(text):
            code = evaluate.main([str(keys), *arguments])
        return code, text.getvalue()

    def test_folder_and_report(self):
        results = self.folder / "results"
        results.mkdir()
        (results / "T01.first.smi").write_text(RIGHT)
        (results / "T02.smi").write_text(RIGHT)
        report = self.folder / "report.json"
        code, text = self.run_script("--folder", str(results), "--json", str(report))
        self.assertEqual(code, 0)
        self.assertIn("1 of 2 on rank 1, 1 listed at all", text)
        self.assertEqual(
            [(v["case"], v["rank"]) for v in json.loads(report.read_text())],
            [("T01", 1), ("T02", None)],
        )

    def test_missing_keys_and_files_are_not_passed_over(self):
        (self.folder / "x.smi").write_text(RIGHT)
        code, text = self.run_script(
            f"T01={self.folder / 'x.smi'}",
            f"T09={self.folder / 'x.smi'}",
            "T02=/nowhere.smi",
        )
        self.assertEqual(code, 1)
        self.assertIn("1 of 3 on rank 1", text)
        self.assertIn("2 without result", text)

    def test_the_right_structure_is_never_printed(self):
        (self.folder / "x.smi").write_text(WRONG[0])
        self.assertNotIn(RIGHT, self.run_script(f"T01={self.folder / 'x.smi'}")[1])


if __name__ == "__main__":
    unittest.main()
