"""Tests for fetch.py. No network: every request is answered from a dictionary.

    python -m unittest discover -s tools/testdata
"""

from __future__ import annotations

import contextlib
import csv
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fetch  # noqa: E402


class Response(io.BytesIO):
    def __init__(self, body: bytes, status: int = 200, headers: dict | None = None):
        super().__init__(body)
        self.status = status
        self.headers = headers or {}


class Web:
    """A tiny web server without a socket; understands Range and counts the bytes it hands out."""

    def __init__(self, pages: dict):
        self.pages = pages
        self.sent = 0
        self.log: list[str] = []
        self.cut_after: int | None = None  # simulate one dropped connection

    def open(self, url, headers=None, method="GET"):
        self.log.append(url)
        if url not in self.pages:
            raise fetch.FetchError(f"{url}: 404")
        body, status, extra = self.pages[url], 200, {}
        match = re.fullmatch(r"bytes=(\d+)-(\d*)", (headers or {}).get("Range", ""))
        if match:
            start, end = int(match[1]), int(match[2] or len(body) - 1)
            extra["Content-Range"] = f"bytes {start}-{end}/{len(body)}"
            body, status = body[start : end + 1], 206
        if self.cut_after is not None:
            body, self.cut_after = body[: self.cut_after], None
        self.sent += len(body)
        return Response(body, status, extra)


def entry(path: str, data: bytes, **where) -> dict:
    return {"path": path, "size": len(data), "sha256": hashlib.sha256(data).hexdigest(), **where}


FID = bytes(range(256)) * 64
SPEC = b"##TITLE= x\n##END=\n"
PIPE = b"\0" * 2048 + FID
COMMIT = "0123456789abcdef0123456789abcdef01234567"
GITHUB = f"https://raw.githubusercontent.com/someone/files/{COMMIT}/"
MIT = f"MIT License\n\nCopyright (c) 2020 Someone\n\n{fetch.MIT_TEXT}\n".encode()


class Fixture(unittest.TestCase):
    def setUp(self):
        packed = io.BytesIO()
        with zipfile.ZipFile(packed, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("top/1/fid", FID)
            archive.writestr("top/big.bin", b"\0\1\2\3" * 10)
        tarred = io.BytesIO()
        with tarfile.open(fileobj=tarred, mode="w:gz") as archive:
            for name, data in (("top/hsqc.pip", PIPE), ("top/other", b"x")):
                info = tarfile.TarInfo(name)
                info.size = len(data)
                archive.addfile(info, io.BytesIO(data))
        self.web = Web(
            {
                "https://nmrxiv.org/api/v1/P1": self.nmrxiv("CC0-1.0"),
                "https://zenodo.org/api/records/7": self.zenodo("cc-by-4.0"),
                "https://example.org/a.zip": packed.getvalue(),
                "https://zenodo.org/api/records/7/files/s.dx/content": SPEC,
                "https://zenodo.org/api/records/7/files/h.tgz/content": tarred.getvalue(),
                GITHUB + "LICENSE": MIT,
                GITHUB + "examples/a.nmrML": SPEC,
            }
        )
        self.datasets = [
            {
                "id": "one",
                "format": "bruker",
                "license": "CC0-1.0",
                "redistributable": True,
                "lab": "x",
                "subsets": ["ci-small", "full"],
                "source": {"kind": "nmrxiv", "project": "P1", "sample": "S1"},
                "files": [entry("1/fid", FID, archive="https://example.org/a.zip", member="top/1/fid")],
            },
            {
                "id": "two",
                "format": "jcamp-dx",
                "license": "CC-BY-4.0",
                "redistributable": True,
                "lab": "y",
                "subsets": ["full"],
                "source": {"kind": "zenodo", "record": 7},
                "files": [entry("s.dx", SPEC, url="https://zenodo.org/api/records/7/files/s.dx/content")],
            },
        ]
        self.mit = {
            "id": "three",
            "format": "nmrml",
            "license": "MIT",
            "redistributable": False,
            "lab": "z",
            "subsets": ["full"],
            "source": {
                "kind": "github",
                "repository": "someone/files",
                "commit": COMMIT,
                "license_file": "LICENSE",
                "license_sha256": hashlib.sha256(MIT).hexdigest(),
            },
            "files": [entry("a.nmrML", SPEC, url=GITHUB + "examples/a.nmrML")],
        }
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dest = Path(folder.name) / "data"
        self.manifest = Path(folder.name) / "manifest.json"
        for patch in (mock.patch.object(fetch, "open_url", self.web.open), mock.patch.object(fetch.time, "sleep")):
            patch.start()
            self.addCleanup(patch.stop)

    @staticmethod
    def nmrxiv(spdx) -> bytes:
        studies = [{"download_url": "https://example.org/a.zip"}, {"download_url": None}]
        return json.dumps({"data": {"license": spdx and {"spdx_id": spdx}, "studies": studies}}).encode()

    @staticmethod
    def zenodo(name) -> bytes:
        return json.dumps({"metadata": {"license": name and {"id": name}}}).encode()

    def run_script(self, *args) -> tuple[int, str]:
        self.manifest.write_text(json.dumps({"datasets": self.datasets}))
        text = io.StringIO()
        with contextlib.redirect_stdout(text), contextlib.redirect_stderr(text):
            code = fetch.main(["--manifest", str(self.manifest), "--dest", str(self.dest), *args])
        return code, text.getvalue()

    def stored(self) -> list[str]:
        return sorted(str(p.relative_to(self.dest)) for p in self.dest.rglob("*") if p.is_file())


class FetchTest(Fixture):
    def test_downloads_and_verifies(self):
        self.assertEqual(self.run_script("--subset", "full")[0], 0)
        self.assertEqual((self.dest / "one/1/fid").read_bytes(), FID)
        self.assertEqual((self.dest / "two/s.dx").read_bytes(), SPEC)
        self.assertEqual(self.run_script("--subset", "full", "--verify")[0], 0)

    def test_default_is_the_small_set(self):
        self.run_script()
        self.assertEqual(self.stored(), ["one/1/fid"])

    def test_second_run_needs_no_network(self):
        self.run_script("--subset", "full")
        self.web.log.clear()
        self.assertEqual(self.run_script("--subset", "full")[0], 0)
        self.assertEqual(self.web.log, [])

    def test_stops_when_the_repository_names_another_license(self):
        for page, name in (("CC-BY-NC-4.0", "nc"), ("CC-BY-SA-4.0", "sa"), ("", "empty"), (None, "none")):
            with self.subTest(name):
                self.web.pages["https://nmrxiv.org/api/v1/P1"] = self.nmrxiv(page)
                code, text = self.run_script("--subset", "full")
                self.assertEqual(code, 2)
                self.assertIn("LICENCE REFUSED", text)
                self.assertIn("which is not accepted", text)
                self.assertEqual(self.stored(), [])

    def test_stops_when_an_accepted_license_differs_from_the_manifest(self):
        self.web.pages["https://nmrxiv.org/api/v1/P1"] = self.nmrxiv("CC-BY-4.0")
        self.assertEqual(self.run_script()[0], 2)
        self.assertEqual(self.stored(), [])

    def test_stops_when_the_license_cannot_be_read(self):
        for page in (None, b"<html>maintenance</html>", b"{}"):
            with self.subTest(page):
                if page is None:
                    self.web.pages.pop("https://nmrxiv.org/api/v1/P1", None)
                else:
                    self.web.pages["https://nmrxiv.org/api/v1/P1"] = page
                self.assertEqual(self.run_script()[0], 2)
                self.assertEqual(self.stored(), [])

    def test_manifest_cannot_widen_the_gate(self):
        self.datasets[0].update(license="CC-BY-NC-4.0", redistributable=False)
        self.web.pages["https://nmrxiv.org/api/v1/P1"] = self.nmrxiv("CC-BY-NC-4.0")
        code, text = self.run_script()
        self.assertEqual(code, 2)
        self.assertIn("the manifest names 'CC-BY-NC-4.0'", text)
        self.datasets[0].update(license="CC0-1.0", redistributable=True, source={"kind": "website"})
        self.assertEqual(self.run_script()[0], 2)
        self.assertEqual(self.stored(), [])

    def test_files_must_belong_to_the_source_whose_license_was_read(self):
        for number, key in ((0, "archive"), (1, "url")):
            with self.subTest(self.datasets[number]["id"]):
                before = self.datasets[number]["files"][0][key]
                self.datasets[number]["files"][0][key] = "https://elsewhere.org/files/s.dx"
                code, text = self.run_script("--subset", "full", "--id", self.datasets[number]["id"])
                self.assertEqual(code, 2)
                self.assertIn("does not belong to the source", text)
                self.datasets[number]["files"][0][key] = before
        self.assertEqual(self.stored(), [])

    def test_reads_members_of_a_tar_archive(self):
        url = "https://zenodo.org/api/records/7/files/h.tgz/content"
        self.datasets[1]["files"] = [entry("hsqc.pip", PIPE, archive=url, member="top/hsqc.pip")]
        self.assertEqual(self.run_script("--id", "two")[0], 0)
        self.assertEqual((self.dest / "two/hsqc.pip").read_bytes(), PIPE)
        self.datasets[1]["files"].append(entry("no", b"x", archive=url, member="top/missing"))
        self.assertEqual(self.run_script("--id", "two")[0], 1)

    def add(self, source: dict, license_id: str, free: bool, **where):
        self.datasets.append({
            "id": "more", "format": "x", "license": license_id, "redistributable": free, "lab": "z", "subsets": ["full"],
            "source": source, "files": [entry("a", SPEC, **where)],
        })  # fmt: skip
        return self.run_script("--id", "more")[0]

    def test_studies_of_metabolights_are_download_only(self):
        base = "https://ftp.ebi.ac.uk/pub/databases/metabolights/studies/public/MTBLS1/"
        self.web.pages[base + "FILES/a"] = SPEC
        self.web.pages[base + "i_Investigation.txt"] = b"Study Title\tx\nComment[License]\tEMBL-EBI Terms of Use\n"
        source = {"kind": "metabolights", "study": "MTBLS1"}
        self.assertEqual(self.add(source, "EMBL-EBI-terms", False, url=base + "FILES/a"), 0)
        self.datasets.pop()
        (self.dest / "more/a").unlink()
        self.assertEqual(self.add(source, "EMBL-EBI-terms", True, url=base + "FILES/a"), 2, "never redistributable")
        self.datasets.pop()
        self.web.pages[base + "i_Investigation.txt"] = b"Comment[License]\tsomething else\n"
        self.assertEqual(self.add(source, "EMBL-EBI-terms", False, url=base + "FILES/a"), 2)

    def test_the_webbook_has_to_offer_the_file(self):
        site = "https://webbook.nist.gov/cgi/cbook.cgi?"
        page = "Copyright for NIST Standard Reference Data is\n governed by <a href='/cgi/cbook.cgi?JCAMP=C1&amp;Index=0&amp;Type=UVVis'>"
        self.web.pages[site + "JCAMP=C1&Index=0&Type=UVVis"] = SPEC
        source = {"kind": "nist-webbook", "compound": "C1", "type": "UVVis"}
        for text, code in ((page.replace("C1&", "C2&"), 2), ("<a>no notice</a>", 2), (page, 0)):
            self.web.pages[site + "ID=C1&Mask=400"] = text.encode()
            self.assertEqual(self.add(source, "NIST-SRD", False, url=site + "JCAMP=C1&Index=0&Type=UVVis"), code)
            self.datasets.pop()

    def test_dataverse_names_licence_and_files(self):
        page = "https://dataverse.harvard.edu/api/datasets/:persistentId/?persistentId=doi:10.7910/DVN/X"
        files = [{"dataFile": {"id": 5}}]
        access = "https://dataverse.harvard.edu/api/access/datafile/"
        self.web.pages[access + "5"] = self.web.pages[access + "6"] = SPEC
        source = {"kind": "dataverse", "record": "10.7910/DVN/X"}
        for spdx, number, code in (("CC-BY-NC-4.0", 5, 2), ("CC0-1.0", 6, 2), ("CC0-1.0", 5, 0)):
            version = {"license": {"rightsIdentifier": spdx}, "files": files}
            self.web.pages[page] = json.dumps({"data": {"latestVersion": version}}).encode()
            self.assertEqual(self.add(source, "CC0-1.0", True, url=f"{access}{number}"), code)
            self.datasets.pop()

    def test_mit_files_from_a_pinned_commit(self):
        self.datasets.append(self.mit)
        self.assertEqual(self.run_script("--id", "three")[0], 0)
        self.assertEqual(self.stored(), ["three/a.nmrML"])

    def test_mit_needs_the_exact_text_and_the_pinned_file(self):
        self.datasets.append(self.mit)
        extra = MIT + b"\nThe files in examples/ are for non-commercial use only.\n"
        note = b"Data: see terms of use\n" + MIT
        changed = MIT.replace(b"Someone", b"Someone Else")
        for name, body, pinned in (
            ("addition", extra, extra),
            ("note above", note, note),
            ("weaker text", MIT.replace(b"sublicense, and/or sell", b"and sublicense"), None),
            ("another file than the pinned one", changed, MIT),
        ):
            with self.subTest(name):
                self.web.pages[GITHUB + "LICENSE"] = body
                self.mit["source"]["license_sha256"] = hashlib.sha256(pinned or body).hexdigest()
                code, text = self.run_script("--id", "three")
                self.assertEqual(code, 2, text)
                self.assertIn("which is not accepted for github", text)
        self.assertEqual(self.stored(), [])

    def test_mit_is_accepted_from_github_only_and_never_as_redistributable(self):
        self.web.pages["https://nmrxiv.org/api/v1/P1"] = self.nmrxiv("MIT")
        self.datasets[0].update(license="MIT", redistributable=False)
        self.assertEqual(self.run_script()[0], 2)
        self.mit["redistributable"] = True
        self.datasets = [self.mit]
        code, text = self.run_script("--id", "three")
        self.assertEqual(code, 2)
        self.assertIn("`redistributable` does not fit", text)

    def test_github_needs_a_full_commit(self):
        for commit in ("main", COMMIT[:12], COMMIT + "/../../x"):
            with self.subTest(commit):
                self.mit["source"]["commit"] = commit
                self.datasets = [self.mit]
                code, text = self.run_script("--id", "three")
                self.assertEqual(code, 2)
                self.assertIn("full commit hash", text)

    def test_wrong_checksum_is_reported_and_not_kept(self):
        self.datasets[0]["files"][0]["sha256"] = "0" * 64
        code, text = self.run_script()
        self.assertEqual(code, 1)
        self.assertIn("SHA-256", text)
        self.assertEqual(self.stored(), [])

    def test_damaged_local_file_is_found_and_repaired(self):
        self.run_script()
        (self.dest / "one/1/fid").write_bytes(FID[:-1] + b"X")
        self.assertEqual(self.run_script("--verify")[0], 1)
        self.assertEqual(self.run_script()[0], 0)
        self.assertEqual((self.dest / "one/1/fid").read_bytes(), FID)

    def test_plain_download_resumes(self):
        part = self.dest / "two/s.dx.part"
        part.parent.mkdir(parents=True)
        part.write_bytes(SPEC[:10])
        self.web.sent = 0
        self.assertEqual(self.run_script("--id", "two")[0], 0)
        license_bytes = len(self.web.pages["https://zenodo.org/api/records/7"])
        self.assertEqual(self.web.sent - license_bytes, len(SPEC) - 10)

    def test_dropped_connection_is_continued(self):
        original = fetch.check_license
        with mock.patch.object(fetch, "check_license", lambda *a: (original(*a), setattr(self.web, "cut_after", 5))):
            self.assertEqual(self.run_script("--id", "two")[0], 0)
        self.assertEqual((self.dest / "two/s.dx").read_bytes(), SPEC)

    def test_paths_cannot_leave_the_folder(self):
        for path in ("../evil", "/etc/evil", "a/../../evil", "c:evil", "a\\..\\evil"):
            with self.subTest(path):
                self.assertRaises(fetch.FetchError, fetch.target_of, self.dest, {"id": "x"}, {"path": path})


class AuditTest(Fixture):
    """Download-only files must neither be in the repository nor be shipped."""

    def setUp(self):
        super().setUp()
        self.root = self.manifest.parent / "repository"
        self.root.mkdir()

    def problems(self) -> list[str]:
        return fetch.audit([*self.datasets, self.mit], self.root)

    def test_clean_repository(self):
        (self.root / "free.dx").write_bytes(FID)
        self.assertEqual(self.problems(), [])

    def test_finds_a_copy_under_any_name(self):
        (self.root / "docs").mkdir()
        (self.root / "docs/sample.xml").write_bytes(SPEC)
        self.datasets = self.datasets[:1]
        self.assertEqual(len(self.problems()), 1)
        self.assertIn("docs/sample.xml: copy of three/a.nmrML", self.problems()[0])

    def test_finds_copies_git_tracks_but_not_ignored_ones(self):
        self.datasets = self.datasets[:1]
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        (self.root / ".gitignore").write_text("/cache/\n")
        (self.root / "cache").mkdir()
        (self.root / "cache/a.nmrML").write_bytes(SPEC)
        self.assertEqual(self.problems(), [])
        (self.root / "new.nmrML").write_bytes(SPEC)
        self.assertEqual(len(self.problems()), 1)

    def test_shipping_is_refused(self):
        self.mit["subsets"].append(fetch.SHIPPED_SUBSET)
        self.assertIn("must not be shipped", self.problems()[0])

    def test_flag_must_match_the_license(self):
        self.mit["redistributable"] = True
        self.assertIn("must be false for MIT", self.problems()[0])
        self.mit["redistributable"] = False
        del self.datasets[0]["redistributable"]
        self.assertIn("one: `redistributable` must be true", self.problems()[0])


class ManifestTest(unittest.TestCase):
    """The committed manifest itself."""

    @classmethod
    def setUpClass(cls):
        cls.datasets = json.loads(fetch.MANIFEST.read_text(encoding="utf-8"))["datasets"]

    def test_entries_are_complete(self):
        needed = {"id", "format", "experiments", "source", "url", "license", "redistributable", "lab", "attribution"}
        needed |= {"subsets", "files", "raw", "processed"}
        for dataset in self.datasets:
            with self.subTest(dataset.get("id")):
                self.assertLessEqual(needed, dataset.keys())
                self.assertIn(dataset["license"], fetch.ACCEPTED_LICENSES[dataset["source"]["kind"]])
                self.assertTrue(dataset["files"])
                self.assertIn("full", dataset["subsets"])
                for item in dataset["files"]:
                    fetch.target_of(Path("/x"), dataset, item)
                    self.assertRegex(item["sha256"], r"^[0-9a-f]{64}$")
                    self.assertTrue(("member" in item and "archive" in item) or "url" in item)

    def test_nothing_download_only_is_in_this_repository_or_shipped(self):
        self.assertEqual(fetch.audit(self.datasets, fetch.REPOSITORY), [])

    def test_ids_and_paths_are_unique(self):
        ids = [dataset["id"] for dataset in self.datasets]
        self.assertEqual(len(ids), len(set(ids)))
        for dataset in self.datasets:
            paths = [item["path"].lower() for item in dataset["files"]]
            self.assertEqual(len(paths), len(set(paths)), dataset["id"])

    def test_sets_for_every_run_stay_small(self):
        for subset, most in (("ci-small", 60e6), ("measuring", 120e6)):
            size = sum(f["size"] for d in self.datasets if subset in d["subsets"] for f in d["files"])
            self.assertTrue(0 < size < most, f"{subset}: {size}")

    def test_the_tests_name_the_datasets_they_measure(self):
        """A set that no test of the processing opens would be downloaded for nothing; one that is misspelt would be skipped."""
        folder = fetch.REPOSITORY / "crates" / "spectro-dsp" / "tests"
        text = "".join((folder / name).read_text(encoding="utf-8") for name in ("limits.rs", "literature.rs", "vendor.rs"))
        for dataset in self.datasets:
            if "measuring" in dataset["subsets"]:
                self.assertIn(f'"{dataset["id"]}"', text)


class ExerciseTest(unittest.TestCase):
    """The tables in testdata/exercises agree with the formula, with each other and with the solver problem."""

    @classmethod
    def setUpClass(cls):
        datasets = json.loads(fetch.MANIFEST.read_text(encoding="utf-8"))["datasets"]
        cls.exercises = {d["id"]: d["exercise"] for d in datasets if "exercise" in d}

    def tables(self):
        for name, exercise in self.exercises.items():
            folder = fetch.REPOSITORY / exercise["folder"]
            with open(folder / "assignment.csv", encoding="utf-8", newline="") as handle:
                atoms = {int(row["atom"]): row for row in csv.DictReader(handle)}
            with open(folder / "correlations.csv", encoding="utf-8", newline="") as handle:
                links = list(csv.DictReader(handle))
            with self.subTest(name):
                yield exercise, atoms, links, (folder / "problem.lsd").read_text(encoding="utf-8")

    def test_there_are_two(self):
        self.assertEqual(len(self.exercises), 2)

    def test_atoms_add_up_to_the_formula(self):
        for exercise, atoms, _, _ in self.tables():
            count = {element: int(n or 1) for element, n in re.findall(r"([A-Z][a-z]?)(\d*)", exercise["formula"])}
            self.assertEqual(sum(row["element"] == "C" for row in atoms.values()), count["C"])
            self.assertEqual(sum(int(row["hydrogens"]) for row in atoms.values()), count["H"])
            numbers = {int(n) for n in re.findall(r":(\d+)\]", exercise["smiles"])}
            self.assertEqual(numbers, set(range(1, sum(n for e, n in count.items() if e != "H") + 1)))
            self.assertLessEqual(set(atoms), numbers)

    def test_signs_and_shifts_fit_the_hydrogen_count(self):
        for _, atoms, _, _ in self.tables():
            for row in atoms.values():
                if row["element"] == "C":
                    self.assertEqual(row["apt_sign"], "+" if int(row["hydrogens"]) % 2 else "-", row)
                    self.assertLess(abs(float(row["delta_c_published"]) - float(row["delta_c_measured"])), 0.75, row)
                    self.assertEqual(bool(row["delta_h_published"]), int(row["hydrogens"]) > 0, row)

    def test_equivalent_atoms_are_mutual_and_alike(self):
        for _, atoms, _, _ in self.tables():
            for number, row in atoms.items():
                for other in map(int, row["equivalent_atoms"].split()):
                    self.assertIn(str(number), atoms[other]["equivalent_atoms"].split())
                    self.assertEqual(row["delta_c_measured"], atoms[other]["delta_c_measured"])

    def test_correlations_name_known_atoms_at_their_shifts(self):
        for _, atoms, links, _ in self.tables():
            self.assertLessEqual({"HSQC", "HMBC", "COSY"}, {link["experiment"] for link in links})
            for link in links:
                first, second = ([atoms[int(n)] for n in link[key].split()] for key in ("atom_f1", "atom_f2"))
                hydrogen = [float(v) for row in second for v in row["delta_h_published"].split()]
                self.assertLess(min(abs(v - float(link["delta_f2"])) for v in hydrogen), 0.05, link)
                if link["experiment"] != "COSY":
                    carbon = [float(row["delta_c_published"]) for row in first]
                    self.assertLess(min(abs(v - float(link["delta_f1"])) for v in carbon), 1.0, link)
                if link["experiment"] == "HSQC":
                    self.assertEqual(link["atom_f1"], link["atom_f2"])
                if link["experiment"] == "HMBC":
                    self.assertTrue(set(re.findall(r"\d", link["bonds"])) & {"2", "3"}, link)

    def test_solver_problem_uses_only_listed_correlations(self):
        for _, atoms, links, problem in self.tables():
            allowed = {
                (link["experiment"], frozenset((a, b)))
                for link in links
                for a in link["atom_f1"].split()
                for b in link["atom_f2"].split()
            }
            lines = [line.split(";")[0].split() for line in problem.splitlines()]
            for command, *rest in (line for line in lines if line and line[0] in ("HMBC", "COSY")):
                *carbons, hydrogen = [word.strip("()") for word in rest]
                for carbon in carbons:
                    self.assertIn((command, frozenset((carbon, hydrogen))), allowed)
            hydrogens = {int(line[1]): line[4] for line in lines if line and line[0] == "MULT"}
            for number, row in atoms.items():
                self.assertEqual(hydrogens[number], row["hydrogens"])


if __name__ == "__main__":
    unittest.main()
