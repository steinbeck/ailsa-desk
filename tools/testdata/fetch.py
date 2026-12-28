#!/usr/bin/env python3
"""Download the Ailsa-Desk test data described in testdata/manifest.json.

Python 3.9 or newer, standard library only.

    export AILSA_DESK_TESTDATA=/some/folder
    python tools/testdata/fetch.py                     # the small set used in CI
    python tools/testdata/fetch.py --subset full       # everything
    python tools/testdata/fetch.py --format jeol-jdf   # one format, any subset
    python tools/testdata/fetch.py --id varian-hygrophorone --id jcamp-ethylbenzene
    python tools/testdata/fetch.py --list
    python tools/testdata/fetch.py --verify            # offline check of what is there

What it guarantees:

* Licence. Before the first byte of a dataset is stored, the licence is read again from the repository that
  hosts it (nmrXiv, Zenodo) and compared with the manifest. The run stops if the repository names another
  licence than the manifest, or one that is not on the list of accepted licences below. If the licence cannot be read,
  nothing is downloaded.
* Integrity. Every file is compared with the size and SHA-256 recorded in the manifest. A file that does not match
  is deleted and reported.
* Resuming. Finished files are kept, an interrupted plain download continues where it stopped. Members of a remote ZIP
  archive are read with HTTP range requests, so that a 200 MB archive is not downloaded for one small file.

Exit status: 0 all good, 1 a file is missing or does not match, 2 licence refused or not readable, 3 wrong usage.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

USER_AGENT = "testdata-fetch/1"  # neutral on purpose: no project, no person
ENV_VAR = "AILSA_DESK_TESTDATA"
MANIFEST = Path(__file__).resolve().parents[2] / "testdata" / "manifest.json"

# The gate. It is code and not part of the manifest on purpose: an edited manifest must not be able to widen it.
ACCEPTED_LICENSES = {"CC0-1.0", "CC-BY-3.0", "CC-BY-4.0"}

# How the repositories spell these licences.
LICENSE_ALIASES = {
    "cc0-1.0": "CC0-1.0",
    "cc-zero": "CC0-1.0",
    "cc-by-3.0": "CC-BY-3.0",
    "cc-by-4.0": "CC-BY-4.0",
    "cc-by": "CC-BY-4.0",  # Zenodo's old identifier for "Creative Commons Attribution 4.0 International"
}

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


def published_license(source: dict, cache: dict) -> str:
    """Ask the hosting repository for the licence. Returns the repository's own identifier."""
    kind = source["kind"]
    key = (kind, source.get("project") or source.get("record"))
    if key not in cache:
        if kind == "nmrxiv":
            data = get_json(f"https://nmrxiv.org/api/v1/{source['project']}")["data"]
            cache[key] = ((data.get("license") or {}).get("spdx_id")) or ""
        elif kind == "zenodo":
            data = get_json(f"https://zenodo.org/api/records/{source['record']}")
            cache[key] = ((data["metadata"].get("license") or {}).get("id")) or ""
        else:
            raise LicenseRefused(f"no licence check for source kind {kind!r}")
    return cache[key]


def check_license(dataset: dict, cache: dict) -> str:
    recorded = dataset["license"]
    if recorded not in ACCEPTED_LICENSES:
        raise LicenseRefused(f"{dataset['id']}: the manifest names {recorded!r}, which is not accepted")
    try:
        raw = published_license(dataset["source"], cache)
    except (FetchError, KeyError, TypeError, ValueError) as error:
        raise LicenseRefused(f"{dataset['id']}: the licence could not be read ({error})") from error
    published = LICENSE_ALIASES.get(raw.lower())
    if published not in ACCEPTED_LICENSES:
        raise LicenseRefused(f"{dataset['id']}: the repository names {raw or 'no licence'!r}, which is not accepted")
    if published != recorded:
        raise LicenseRefused(f"{dataset['id']}: the repository names {published}, the manifest {recorded}")
    return published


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


def fetch_member(archive: zipfile.ZipFile, target: Path, entry: dict) -> None:
    part = target.with_name(target.name + ".part")
    try:
        with archive.open(entry["member"]) as source, open(part, "wb") as out:
            for chunk in iter(lambda: source.read(1 << 18), b""):
                out.write(chunk)
    except (KeyError, zipfile.BadZipFile) as error:
        raise FetchError(f"{entry['member']}: {error}") from error
    finish(part, target, entry)


def fetch_dataset(dataset: dict, root: Path, licenses: dict, say) -> list[str]:
    todo = [entry for entry in dataset["files"] if not is_good(target_of(root, dataset, entry), entry)]
    if not todo:
        say(f"ok        {dataset['id']} ({len(dataset['files'])} files, already complete)")
        return []
    check_license(dataset, licenses)
    problems: list[str] = []
    archives: dict[str, zipfile.ZipFile] = {}
    for entry in todo:
        target = target_of(root, dataset, entry)
        target.parent.mkdir(parents=True, exist_ok=True)
        try:
            if "member" in entry:
                url = entry["archive"]
                if url not in archives:
                    archives[url] = zipfile.ZipFile(io.BufferedReader(RemoteFile(url), 1 << 16))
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
    parser.add_argument("--subset", choices=["ci-small", "full"], help="default: ci-small")
    parser.add_argument("--format", action="append", help="only this format (repeatable)")
    parser.add_argument("--id", action="append", help="only this dataset (repeatable)")
    parser.add_argument("--dest", type=Path, help=f"target folder, default ${ENV_VAR}")
    parser.add_argument("--manifest", type=Path, default=MANIFEST)
    parser.add_argument("--list", action="store_true", help="show the selection and stop")
    parser.add_argument("--verify", action="store_true", help="check the files on disk without using the network")
    args = parser.parse_args(argv)

    with open(args.manifest, encoding="utf-8") as handle:
        manifest = json.load(handle)
    datasets = select(manifest, args)

    if args.list:
        for dataset in datasets:
            size = sum(entry["size"] for entry in dataset["files"]) / 1e6
            print(f"{dataset['id']:38} {dataset['format']:14} {size:8.1f} MB  {dataset['license']:10} {dataset['lab']}")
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
