#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Says whether the AILSA skill has moved on since the instructions in strategy/ were compared with it.

    python3 tools/skill.py                      # with the public repository of the skill
    python3 tools/skill.py --from <its clone>   # with a clone on this computer, as it is checked out

`strategy/skill.json` holds the state that was compared: version, and the hash git gives the folder of the skill, which changes with every
letter in it. Exit code 0: nothing new. 1: there is a newer version, or the text changed without one. 2: it could not be found out. What to do
then is in strategy/README.md. Nothing of the skill is copied or carried out.
"""

import argparse
import json
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COMPARED = ROOT / "strategy" / "skill.json"


class Unknown(Exception):
    """The present state of the skill could not be found out."""


def version_in(index: str) -> str:
    """The version as INDEX.md states it in its head."""
    head = index.split("\n---", 1)[0]
    found = re.search(r'^\s*version:\s*"?(\d+(?:\.\d+)+)"?\s*$', head, re.MULTILINE)
    if not found:
        raise Unknown("INDEX.md states no version")
    return found.group(1)


def in_order(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def verdict(compared: dict, version: str, tree: str) -> str | None:
    """What has to be said about the present state; nothing if it is the one that was compared."""
    if in_order(version) > in_order(compared["version"]):
        return f"The skill is at {version}. The instructions were compared with {compared['version']}."
    if tree != compared["tree"]:
        return f"The text of the skill changed since the comparison, and its version is {version} (compared: {compared['version']})."
    return None


def fetch(address: str) -> bytes:
    request = urllib.request.Request(address, headers={"User-Agent": "skill-check"})
    try:
        with urllib.request.urlopen(request, timeout=30) as answer:
            return answer.read(2_000_000)
    except (urllib.error.URLError, TimeoutError) as error:
        raise Unknown(f"{address}: {error}") from error


def public(compared: dict) -> tuple[str, str]:
    """Version and hash of the folder in the public repository."""
    name, branch, path = compared["repository"], compared["branch"], compared["path"]
    index = fetch(f"https://raw.githubusercontent.com/{name}/{branch}/{path}/INDEX.md").decode("utf-8", "replace")
    above, _, folder = path.rpartition("/")
    listing = json.loads(fetch(f"https://api.github.com/repos/{name}/contents/{above}?ref={branch}"))
    hashes = [entry["sha"] for entry in listing if entry["name"] == folder and entry["type"] == "dir"]
    if len(hashes) != 1:
        raise Unknown(f"{path} is not in the repository any more")
    return version_in(index), hashes[0]


def local(compared: dict, clone: Path) -> tuple[str, str]:
    def git(*words: str) -> str:
        done = subprocess.run(["git", "-C", str(clone), *words], capture_output=True, text=True, encoding="utf-8", check=False)
        if done.returncode:
            raise Unknown(done.stderr.strip())
        return done.stdout

    path = compared["path"]
    return version_in(git("show", f"HEAD:{path}/INDEX.md")), git("rev-parse", f"HEAD:{path}").strip()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--from", dest="clone", type=Path)
    given = parser.parse_args()
    compared = json.loads(COMPARED.read_text(encoding="utf-8"))
    try:
        version, tree = local(compared, given.clone) if given.clone else public(compared)
    except Unknown as error:
        print(f"Not found out: {error}", file=sys.stderr)
        return 2
    words = verdict(compared, version, tree)
    if words:
        print(f"{words} See strategy/README.md.")
        return 1
    print(f"Compared with the present state of the skill, {version}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
