#!/usr/bin/env python3
"""Download the Ailsa-Desk test data described in testdata/manifest.json.

Python 3.9 or newer, standard library only.

    export AILSA_DESK_TESTDATA=/some/folder
    python tools/testdata/fetch.py                     # the small set used in CI
    python tools/testdata/fetch.py --subset exercise   # two complete cases with published assignment
    python tools/testdata/fetch.py --subset measuring  # spectra the processing and measuring are compared on, in CI too
    python tools/testdata/fetch.py --subset full       # everything
    python tools/testdata/fetch.py --format jeol-jdf   # one format, any subset
    python tools/testdata/fetch.py --id varian-hygrophorone --id jcamp-ethylbenzene
    python tools/testdata/fetch.py --list
    python tools/testdata/fetch.py --verify            # offline check of what is there
    python tools/testdata/fetch.py --audit             # offline check that nothing download-only is in the repository

What it guarantees:

* Licence. Before the first byte of a dataset is stored, the licence is read again from the place that hosts it
  and compared with the manifest. For nmrXiv, Zenodo and Dataverse that is the licence field of the record, for MetaboLights
  the licence line of the study, for GitHub the licence file at the pinned commit, word for word, and for the NIST WebBook the
  page of the compound, which has to offer the file for download. The run stops if the answer is another licence than the one in the
  manifest, or one that is not accepted for this kind of source. If the licence cannot be read, nothing is downloaded.
* Redistribution. Data under CC0 or CC BY may be copied into this repository or shipped with the application. All other
  files may only be downloaded by this script (`"redistributable": false`). --audit fails if such a file is
  found in the repository or belongs to the subset that is shipped with the application.
* Integrity. Every file is compared with the size and SHA-256 recorded in the manifest. A file that does not match
  is deleted and reported.
* Resuming. Finished files are kept, an interrupted plain download continues where it stopped. Members of a remote ZIP
  archive are read with HTTP range requests, so that a 200 MB archive is not downloaded for one small file.

Exit status: 0 all good, 1 a file is missing or does not match or the audit failed, 2 licence refused or not readable, 3 wrong usage.
"""

from __future__ import annotations

import argparse
import hashlib
import html
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

USER_AGENT = "testdata-fetch/1"  # neutral on purpose: no project, no person
ENV_VAR = "AILSA_DESK_TESTDATA"
REPOSITORY = Path(__file__).resolve().parents[2]
MANIFEST = REPOSITORY / "testdata" / "manifest.json"

# The gate. It is code and not part of the manifest on purpose: an edited manifest must not be able to widen it.
REDISTRIBUTABLE = {"CC0-1.0", "CC-BY-3.0", "CC-BY-4.0"}
ACCEPTED_LICENSES = {
    "nmrxiv": REDISTRIBUTABLE,
    "zenodo": REDISTRIBUTABLE,
    "dataverse": REDISTRIBUTABLE,
    # Download only, see `redistributable`.
    "github": {"MIT"},
    "metabolights": {"EMBL-EBI-terms"},  # no restriction beyond those of the owner, who states none, and no licence either
    "nist-webbook": {"NIST-SRD"},  # copyright of the United States; the site offers each spectrum for download
}

# Seconds between two requests, as the robots.txt of the host asks for.
PAUSE = {"webbook.nist.gov": 5}

# Datasets in this subset are packed into the application. None yet; the name is reserved so that the audit can guard it.
SHIPPED_SUBSET = "app"

# How the repositories spell these licences.
LICENSE_ALIASES = {
    "cc0-1.0": "CC0-1.0",
    "cc-zero": "CC0-1.0",
    "cc-by-3.0": "CC-BY-3.0",
    "cc-by-4.0": "CC-BY-4.0",
    "mit": "MIT",
    "embl-ebi terms of use": "EMBL-EBI-terms",
    "nist-srd": "NIST-SRD",
    "cc-by": "CC-BY-4.0",  # Zenodo's old identifier for "Creative Commons Attribution 4.0 International"
}

# The MIT licence after its title and copyright lines, with all white space reduced to single blanks.
MIT_TEXT = (
    "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated "
    'documentation files (the "Software"), to deal in the Software without restriction, including without limitation '
    "the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to "
    "permit persons to whom the Software is furnished to do so, subject to the following conditions: The above "
    "copyright notice and this permission notice shall be included in all copies or substantial portions of the "
    'Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT '
    "LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT "
    "SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION "
    "OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER "
    "DEALINGS IN THE SOFTWARE."
)

BLOCK = 1 << 18
RETRIES = 8
TIMEOUT = 45  # seconds without a byte; Zenodo sometimes accepts a connection and then stays silent


class LicenseRefused(Exception):
    """The licence is missing, unknown, not accepted, or differs from the manifest."""


class FetchError(Exception):
    """A download failed for good or its content does not match the manifest."""


# --------------------------------------------------------------------------------------------------------------------
# HTTP


def open_url(url: str, headers: dict | None = None, method: str = "GET"):
    """Open an https URL, retrying on network errors, 429 and 5xx."""
    if not url.startswith("https://"):
        raise FetchError(f"refusing a URL that is not https: {url}")
    last: Exception | None = None
    time.sleep(PAUSE.get(urllib.parse.urlsplit(url).hostname or "", 0))
    for attempt in range(RETRIES):
        request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, **(headers or {})}, method=method)
        try:
            return urllib.request.urlopen(request, timeout=TIMEOUT)
        except urllib.error.HTTPError as error:
            last = error
            if error.code not in (408, 429, 500, 502, 503, 504):
                break
            wait = error.headers.get("Retry-After", "")
            time.sleep(min(int(wait), 120) if wait.isdigit() else 3 * (attempt + 1))
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            last = error
            time.sleep(3 * (attempt + 1))
    raise FetchError(f"{url}: {last}")


def get_json(url: str) -> dict:
    for attempt in range(3):
        try:
            with open_url(url, {"Accept": "application/json"}) as response:
                return json.load(response)
        except (json.JSONDecodeError, TimeoutError, ConnectionError, OSError) as error:
            last = error
            time.sleep(3 * (attempt + 1))
    raise FetchError(f"{url}: {last}")


class RemoteFile(io.RawIOBase):
    """A seekable read-only file over HTTP range requests, enough for zipfile.ZipFile."""

    def __init__(self, url: str):
        self.url = url
        with open_url(url, {"Range": "bytes=0-0"}) as response:
            content_range = response.headers.get("Content-Range", "")
            if response.status != 206 or "/" not in content_range:
                raise FetchError(f"{url}: the server does not support range requests")
            self.size = int(content_range.rsplit("/", 1)[1])
        self.pos = 0
        self.cache: dict[int, bytes] = {}

    def seekable(self) -> bool:
        return True

    def readable(self) -> bool:
        return True

    def tell(self) -> int:
        return self.pos

    def seek(self, offset: int, whence: int = io.SEEK_SET) -> int:
        self.pos = {io.SEEK_SET: 0, io.SEEK_CUR: self.pos, io.SEEK_END: self.size}[whence] + offset
        return self.pos

    def _block(self, number: int) -> bytes:
        if number not in self.cache:
            start = number * BLOCK
            end = min(start + BLOCK, self.size) - 1
            for attempt in range(RETRIES):
                try:
                    with open_url(self.url, {"Range": f"bytes={start}-{end}"}) as response:
                        data = response.read()
                    if response.status == 206 and len(data) == end - start + 1:
                        break
                except (TimeoutError, ConnectionError, OSError):
                    pass
                time.sleep(2 * (attempt + 1))
            else:
                raise FetchError(f"{self.url}: bytes {start}-{end} could not be read")
            if len(self.cache) > 64:
                self.cache.pop(next(iter(self.cache)))
            self.cache[number] = data
        return self.cache[number]

    def readinto(self, buffer) -> int:
        count = min(len(buffer), self.size - self.pos)
        if count <= 0:
            return 0
        number, offset = divmod(self.pos, BLOCK)
        part = self._block(number)[offset : offset + count]
        buffer[: len(part)] = part
        self.pos += len(part)
        return len(part)


# --------------------------------------------------------------------------------------------------------------------
# Licence


def github_base(source: dict) -> str:
    """The address below which every file of a GitHub source has to live: one repository at one full commit."""
    repository, commit = source["repository"], source["commit"]
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repository) or not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise LicenseRefused(f"not a repository with a full commit hash: {repository!r} at {commit!r}")
    return f"https://raw.githubusercontent.com/{repository}/{commit}/"


def is_mit(text: str) -> bool:
    """True for the unchanged MIT text, preceded only by its title and by copyright lines."""
    head, found, rest = text.partition("Permission is hereby granted")
    lines = [line.strip() for line in head.splitlines() if line.strip()]
    titles = {"mit license", "the mit license", "the mit license (mit)"}
    return (
        bool(found)
        and all(line.lower() in titles or line.lower().startswith("copyright") for line in lines)
        and " ".join((found + rest).split()) == MIT_TEXT
    )


def metabolights_base(source: dict) -> str:
    if not re.fullmatch(r"MTBLS\d+", source["study"]):
        raise LicenseRefused(f"not a study of MetaboLights: {source['study']!r}")
    return f"https://ftp.ebi.ac.uk/pub/databases/metabolights/studies/public/{source['study']}/"


def webbook_file(source: dict) -> str:
    """The address of a spectrum as the page of the compound gives it."""
    if not re.fullmatch(r"C\d+", source["compound"]) or source["type"] not in ("UVVis", "IR"):
        raise LicenseRefused(f"not a spectrum of the WebBook: {source['compound']!r}, {source['type']!r}")
    return f"/cgi/cbook.cgi?JCAMP={source['compound']}&Index=0&Type={source['type']}"


def webbook_license(source: dict) -> str:
    """`NIST-SRD` if the page of the compound carries the notice of the collection and offers this very file."""
    mask = {"UVVis": 400, "IR": 80}
    offered = webbook_file(source)
    with open_url(f"https://webbook.nist.gov/cgi/cbook.cgi?ID={source['compound']}&Mask={mask[source['type']]}") as response:
        page = html.unescape(response.read().decode("utf-8", "replace"))
    notice = "Copyright for NIST Standard Reference Data is governed by" in " ".join(page.split())
    return "NIST-SRD" if notice and offered in page else "a page without the notice or the file"


def published_license(source: dict, cache: dict) -> str:
    """Ask the place that hosts the data for the licence. Returns its own identifier for it."""
    kind = source["kind"]
    key = (kind, *(str(source.get(k)) for k in ("project", "record", "repository", "commit", "study", "compound", "type")))
    if key not in cache:
        if kind == "nmrxiv":
            data = get_json(f"https://nmrxiv.org/api/v1/{source['project']}")["data"]
            cache[key] = ((data.get("license") or {}).get("spdx_id")) or ""
            cache[("archives", source["project"])] = {
                urllib.parse.unquote(study.get("download_url") or "") for study in data.get("studies") or []
            }
        elif kind == "zenodo":
            data = get_json(f"https://zenodo.org/api/records/{source['record']}")
            cache[key] = ((data["metadata"].get("license") or {}).get("id")) or ""
        elif kind == "github":
            with open_url(github_base(source) + source["license_file"]) as response:
                body = response.read()
            cache[key] = "MIT" if is_mit(body.decode("utf-8", "replace")) else "a text that is not the MIT licence"
            if hashlib.sha256(body).hexdigest() != source["license_sha256"]:
                cache[key] = "a licence file that differs from the pinned one"
        elif kind == "dataverse":
            data = get_json(f"https://dataverse.harvard.edu/api/datasets/:persistentId/?persistentId=doi:{source['record']}")
            version = data["data"]["latestVersion"]
            cache[key] = ((version.get("license") or {}).get("rightsIdentifier")) or ""
            cache[("archives", source["record"])] = {
                f"https://dataverse.harvard.edu/api/access/datafile/{f['dataFile']['id']}" for f in version["files"]
            }
        elif kind == "metabolights":
            with open_url(metabolights_base(source) + "i_Investigation.txt") as response:
                lines = response.read().decode("utf-8", "replace").splitlines()
            found = [line.partition("\t")[2].strip(' "') for line in lines if line.startswith("Comment[License]")]
            cache[key] = found[0] if len(found) == 1 else ""
        elif kind == "nist-webbook":
            cache[key] = webbook_license(source)
        else:
            raise LicenseRefused(f"no licence check for source kind {kind!r}")
    return cache[key]


def check_addresses(dataset: dict, cache: dict) -> None:
    """The licence was read for one project, record or commit, so the files have to come from there and nowhere else."""
    source = dataset["source"]
    if source["kind"] == "zenodo":
        base = f"https://zenodo.org/api/records/{source['record']}/files/"
    elif source["kind"] == "github":
        base = github_base(source)
    elif source["kind"] == "metabolights":
        base = metabolights_base(source)
    elif source["kind"] == "nist-webbook":
        base = "https://webbook.nist.gov" + webbook_file(source)
    else:
        base = "https://"
    listed = cache.get(("archives", source.get("project") or source.get("record")), set())
    for entry in dataset["files"]:
        address = entry.get("url") or entry["archive"]
        foreign = source["kind"] in ("nmrxiv", "dataverse") and urllib.parse.unquote(address) not in listed
        if foreign or not address.startswith(base) or "/../" in address:
            raise LicenseRefused(f"{dataset['id']}: {address} does not belong to the source the licence was read for")


def check_license(dataset: dict, cache: dict) -> str:
    recorded, kind = dataset["license"], dataset["source"]["kind"]
    accepted = ACCEPTED_LICENSES.get(kind, set())
    if recorded not in accepted:
        raise LicenseRefused(f"{dataset['id']}: the manifest names {recorded!r}, which is not accepted for {kind}")
    if dataset["redistributable"] is not (recorded in REDISTRIBUTABLE):
        raise LicenseRefused(f"{dataset['id']}: `redistributable` does not fit the licence {recorded}")
    try:
        raw = published_license(dataset["source"], cache)
    except (FetchError, KeyError, TypeError, ValueError) as error:
        raise LicenseRefused(f"{dataset['id']}: the licence could not be read ({error})") from error
    published = LICENSE_ALIASES.get(raw.lower())
    if published not in accepted:
        raise LicenseRefused(f"{dataset['id']}: the source names {raw or 'no licence'!r}, which is not accepted for {kind}")
    if published != recorded:
        raise LicenseRefused(f"{dataset['id']}: the source names {published}, the manifest {recorded}")
    check_addresses(dataset, cache)
    return published


def repository_files(root: Path) -> list[Path]:
    """All files git tracks or would add. Without git: everything outside hidden folders and the download cache."""
    try:
        command = ["git", "-C", str(root), "ls-files", "-z", "--cached", "--others", "--exclude-standard"]
        names = subprocess.run(command, capture_output=True, check=True).stdout.decode("utf-8", "surrogateescape")
        return [root / name for name in names.split("\0") if name]
    except (OSError, subprocess.CalledProcessError):
        skip = root / "testdata" / "cache"
        found = (path for path in root.rglob("*") if skip not in path.parents)
        return [path for path in found if not any(part.startswith(".") for part in path.relative_to(root).parts)]


def audit(datasets: list[dict], root: Path) -> list[str]:
    """Problems with data that may be downloaded but not passed on. Offline."""
    problems = []
    download_only: dict[tuple, str] = {}
    for dataset in datasets:
        free = dataset["license"] in REDISTRIBUTABLE
        if dataset.get("redistributable") is not free:
            problems.append(f"{dataset['id']}: `redistributable` must be {str(free).lower()} for {dataset['license']}")
        if not free or dataset.get("redistributable") is not True:
            if SHIPPED_SUBSET in dataset["subsets"]:
                problems.append(f"{dataset['id']}: {dataset['license']} data must not be shipped with the application")
            for entry in dataset["files"]:
                download_only[(entry["size"], entry["sha256"])] = f"{dataset['id']}/{entry['path']}"
    sizes = {size for size, _ in download_only}
    for path in repository_files(root):
        if path.is_file() and not path.is_symlink() and path.stat().st_size in sizes:
            name = download_only.get((path.stat().st_size, sha256_of(path)))
            if name:
                problems.append(f"{path.relative_to(root)}: copy of {name}, which must not be in the repository")
    return problems


# --------------------------------------------------------------------------------------------------------------------
# Files


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def is_good(path: Path, entry: dict) -> bool:
    return path.is_file() and path.stat().st_size == entry["size"] and sha256_of(path) == entry["sha256"]


def target_of(root: Path, dataset: dict, entry: dict) -> Path:
    """The local path of a file; refuses anything that would leave the dataset folder."""
    relative = PurePosixPath(entry["path"])
    if relative.is_absolute() or ".." in relative.parts or "\\" in entry["path"] or ":" in entry["path"]:
        raise FetchError(f"{dataset['id']}: unsafe path {entry['path']!r}")
    return root / dataset["id"] / Path(*relative.parts)


def finish(part: Path, target: Path, entry: dict) -> None:
    if part.stat().st_size != entry["size"] or sha256_of(part) != entry["sha256"]:
        part.unlink()
        raise FetchError(f"{target.name}: size or SHA-256 differs from the manifest")
    os.replace(part, target)


def fetch_plain(url: str, target: Path, entry: dict) -> None:
    part = target.with_name(target.name + ".part")
    for attempt in range(RETRIES):
        have = part.stat().st_size if part.exists() else 0
        if have > entry["size"]:
            part.unlink()
            have = 0
        if have == entry["size"]:
            break
        try:
            with open_url(url, {"Range": f"bytes={have}-"} if have else None) as response:
                resumed = have > 0 and response.status == 206
                with open(part, "ab" if resumed else "wb") as out:
                    for chunk in iter(lambda: response.read(1 << 18), b""):
                        out.write(chunk)
        except (TimeoutError, ConnectionError, OSError):
            time.sleep(3 * (attempt + 1))
    if not part.exists():
        raise FetchError(f"{url}: nothing received")
    finish(part, target, entry)


class TarMembers:
    """Members of a .tar.gz archive. It has no index, so it is downloaded once into a temporary file."""

    def __init__(self, url: str):
        self.file = tempfile.TemporaryFile()
        try:
            with open_url(url) as response:
                for chunk in iter(lambda: response.read(1 << 18), b""):
                    self.file.write(chunk)
            self.file.seek(0)
            self.archive = tarfile.open(fileobj=self.file, mode="r:gz")
        except (tarfile.TarError, EOFError, TimeoutError, ConnectionError, OSError) as error:
            raise FetchError(f"{url}: {error}") from error

    def open(self, name: str):
        member = self.archive.getmember(name)
        if not member.isfile():
            raise KeyError(f"{name} is not a regular file")
        return self.archive.extractfile(member)


def open_archive(url: str):
    if url.removesuffix("/content").endswith((".tgz", ".tar.gz")):
        return TarMembers(url)
    return zipfile.ZipFile(io.BufferedReader(RemoteFile(url), 1 << 16))


def fetch_member(archive, target: Path, entry: dict) -> None:
    part = target.with_name(target.name + ".part")
    try:
        with archive.open(entry["member"]) as source, open(part, "wb") as out:
            for chunk in iter(lambda: source.read(1 << 18), b""):
                out.write(chunk)
    except (KeyError, zipfile.BadZipFile, tarfile.TarError, EOFError) as error:
        raise FetchError(f"{entry['member']}: {error}") from error
    finish(part, target, entry)


def fetch_dataset(dataset: dict, root: Path, licenses: dict, say) -> list[str]:
    todo = [entry for entry in dataset["files"] if not is_good(target_of(root, dataset, entry), entry)]
    if not todo:
        say(f"ok        {dataset['id']} ({len(dataset['files'])} files, already complete)")
        return []
    check_license(dataset, licenses)
    problems: list[str] = []
    archives: dict = {}
    for entry in todo:
        target = target_of(root, dataset, entry)
        target.parent.mkdir(parents=True, exist_ok=True)
        try:
            if "member" in entry:
                url = entry["archive"]
                if url not in archives:
                    archives[url] = open_archive(url)
                fetch_member(archives[url], target, entry)
            else:
                fetch_plain(entry["url"], target, entry)
        except (FetchError, zipfile.BadZipFile) as error:
            problems.append(f"{dataset['id']}/{entry['path']}: {error}")
    size = sum(entry["size"] for entry in todo) / 1e6
    say(f"{'fetched' if not problems else 'FAILED':9} {dataset['id']} ({len(todo)} files, {size:.1f} MB)")
    return problems


# --------------------------------------------------------------------------------------------------------------------
# Command line


def select(manifest: dict, args: argparse.Namespace) -> list[dict]:
    datasets = manifest["datasets"]
    if args.id:
        known = {dataset["id"] for dataset in datasets}
        unknown = [name for name in args.id if name not in known]
        if unknown:
            raise SystemExit(f"unknown dataset: {', '.join(unknown)}")
        return [dataset for dataset in datasets if dataset["id"] in args.id]
    if args.format:
        datasets = [dataset for dataset in datasets if dataset["format"] in args.format]
        return [dataset for dataset in datasets if not args.subset or args.subset in dataset["subsets"]]
    return [dataset for dataset in datasets if (args.subset or "ci-small") in dataset["subsets"]]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Download and check the Ailsa-Desk test data.")
    parser.add_argument("--subset", choices=["ci-small", "exercise", "measuring", "full", SHIPPED_SUBSET], help="default: ci-small")
    parser.add_argument("--format", action="append", help="only this format (repeatable)")
    parser.add_argument("--id", action="append", help="only this dataset (repeatable)")
    parser.add_argument("--dest", type=Path, help=f"target folder, default ${ENV_VAR}")
    parser.add_argument("--manifest", type=Path, default=MANIFEST)
    parser.add_argument("--list", action="store_true", help="show the selection and stop")
    parser.add_argument("--verify", action="store_true", help="check the files on disk without using the network")
    parser.add_argument("--audit", action="store_true", help="check that no download-only file is in the repository")
    args = parser.parse_args(argv)

    with open(args.manifest, encoding="utf-8") as handle:
        manifest = json.load(handle)
    if args.audit:
        problems = audit(manifest["datasets"], REPOSITORY)
        for problem in problems:
            print(f"PROBLEM: {problem}", file=sys.stderr)
        print("audit: " + (f"{len(problems)} problems" if problems else "nothing download-only in the repository"))
        return 1 if problems else 0
    datasets = select(manifest, args)

    if args.list:
        for dataset in datasets:
            size = sum(entry["size"] for entry in dataset["files"]) / 1e6
            note = "" if dataset["redistributable"] else "  [download only]"
            print(f"{dataset['id']:38} {dataset['format']:14} {size:8.1f} MB  {dataset['license']:10} {dataset['lab']}{note}")
        print(f"{len(datasets)} datasets, {sum(e['size'] for d in datasets for e in d['files']) / 1e6:.1f} MB")
        return 0

    root = args.dest or (Path(os.environ[ENV_VAR]) if os.environ.get(ENV_VAR) else None)
    if root is None:
        parser.error(f"set {ENV_VAR} or pass --dest")
    problems: list[str] = []
    if args.verify:
        for dataset in datasets:
            bad = [e["path"] for e in dataset["files"] if not is_good(target_of(root, dataset, e), e)]
            print(f"{'ok' if not bad else 'BAD':9} {dataset['id']}")
            problems += [f"{dataset['id']}/{path}: missing or different" for path in bad]
    else:
        licenses: dict = {}
        try:
            for dataset in datasets:
                problems += fetch_dataset(dataset, root, licenses, lambda text: print(text, flush=True))
        except LicenseRefused as error:
            print(f"LICENCE REFUSED: {error}", file=sys.stderr)
            return 2
    for problem in problems:
        print(f"PROBLEM: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
