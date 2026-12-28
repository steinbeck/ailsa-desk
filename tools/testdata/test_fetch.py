"""Tests for fetch.py. No network: every request is answered from a dictionary.

    python -m unittest discover -s tools/testdata
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import re
import sys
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


class FetchTest(unittest.TestCase):
    def setUp(self):
        packed = io.BytesIO()
        with zipfile.ZipFile(packed, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("top/1/fid", FID)
            archive.writestr("top/big.bin", b"\0\1\2\3" * 10)
        self.web = Web(
            {
                "https://nmrxiv.org/api/v1/P1": self.nmrxiv("CC0-1.0"),
                "https://zenodo.org/api/records/7": self.zenodo("cc-by-4.0"),
                "https://example.org/a.zip": packed.getvalue(),
                "https://example.org/s.dx": SPEC,
            }
        )
        self.datasets = [
            {
                "id": "one",
                "format": "bruker",
                "license": "CC0-1.0",
                "lab": "x",
                "subsets": ["ci-small", "full"],
                "source": {"kind": "nmrxiv", "project": "P1", "sample": "S1"},
                "files": [entry("1/fid", FID, archive="https://example.org/a.zip", member="top/1/fid")],
            },
            {
                "id": "two",
                "format": "jcamp-dx",
                "license": "CC-BY-4.0",
                "lab": "y",
                "subsets": ["full"],
                "source": {"kind": "zenodo", "record": 7},
                "files": [entry("s.dx", SPEC, url="https://example.org/s.dx")],
            },
        ]
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dest = Path(folder.name) / "data"
        self.manifest = Path(folder.name) / "manifest.json"
        for patch in (mock.patch.object(fetch, "open_url", self.web.open), mock.patch.object(fetch.time, "sleep")):
            patch.start()
            self.addCleanup(patch.stop)

    @staticmethod
    def nmrxiv(spdx) -> bytes:
        return json.dumps({"data": {"license": spdx and {"spdx_id": spdx}}}).encode()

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
        self.datasets[0]["license"] = "CC-BY-NC-4.0"
        self.web.pages["https://nmrxiv.org/api/v1/P1"] = self.nmrxiv("CC-BY-NC-4.0")
        code, text = self.run_script()
        self.assertEqual(code, 2)
        self.assertIn("the manifest names 'CC-BY-NC-4.0'", text)
        self.datasets[0].update(license="CC0-1.0", source={"kind": "website"})
        self.assertEqual(self.run_script()[0], 2)
        self.assertEqual(self.stored(), [])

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


class ManifestTest(unittest.TestCase):
    """The committed manifest itself."""

    @classmethod
    def setUpClass(cls):
        cls.datasets = json.loads(fetch.MANIFEST.read_text(encoding="utf-8"))["datasets"]

    def test_entries_are_complete(self):
        needed = {"id", "format", "experiments", "source", "doi", "url", "license", "lab", "attribution", "subsets", "files"}
        for dataset in self.datasets:
            with self.subTest(dataset.get("id")):
                self.assertLessEqual(needed, dataset.keys())
                self.assertIn(dataset["license"], fetch.ACCEPTED_LICENSES)
                self.assertTrue(dataset["files"])
                self.assertIn("full", dataset["subsets"])
                for item in dataset["files"]:
                    fetch.target_of(Path("/x"), dataset, item)
                    self.assertRegex(item["sha256"], r"^[0-9a-f]{64}$")
                    self.assertTrue(("member" in item and "archive" in item) or "url" in item)

    def test_ids_and_paths_are_unique(self):
        ids = [dataset["id"] for dataset in self.datasets]
        self.assertEqual(len(ids), len(set(ids)))
        for dataset in self.datasets:
            paths = [item["path"].lower() for item in dataset["files"]]
            self.assertEqual(len(paths), len(set(paths)), dataset["id"])

    def test_small_set_stays_small(self):
        size = sum(f["size"] for d in self.datasets if "ci-small" in d["subsets"] for f in d["files"])
        self.assertLess(size, 60e6)


if __name__ == "__main__":
    unittest.main()
