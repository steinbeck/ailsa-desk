#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Holds every npm package against the licences this project allows.

    python3 tools/npm_licences.py [package-lock.json ...]

The list is the one in `deny.toml`, which cargo-deny applies to the Rust crates, so there is one list and not two. Without an
argument all lock files in the repository are looked at, also those of a folder added later. A package without a licence, or with
one that cannot be read, is an error. So is an exception that nothing needs any more.
"""

import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Name of the package: licence and reason. Exceptions hold only for tools that the lock file marks as "dev": those run while the
# app is built or tested and are not shipped. A package that is shipped needs a licence from deny.toml.
BLUE_OAK = "permissive, without conditions beyond passing on the text or a link; not in deny.toml because no crate needs it"
EXCEPTIONS = {
    "@isaacs/nonrecursive-glob-match": ("BlueOak-1.0.0", BLUE_OAK),
    "graceful-fs": ("BlueOak-1.0.0", BLUE_OAK),
    "isexe": ("BlueOak-1.0.0", BLUE_OAK),
    "minimatch": ("BlueOak-1.0.0", BLUE_OAK),
    "sax": ("BlueOak-1.0.0", BLUE_OAK),
    "tar": ("BlueOak-1.0.0", BLUE_OAK),
    "argparse": ("Python-2.0", "licence of Python itself, permissive; reads YAML and options for electron-builder"),
    "truncate-utf8-bytes": ("WTFPL", "allows everything; shortens file names for electron-builder"),
}


def fits(expression, allowed):
    """Whether an SPDX expression can be met with the allowed licences. Raises ValueError if it is none."""
    words = re.findall(r"[()]|[^\s()]+", expression)

    def take(expected=None):
        if not words or (expected and words[0] != expected):
            raise ValueError(expression)
        return words.pop(0)

    def one():
        if words and words[0] == "(":
            take("(")
            result = either()
            take(")")
            return result
        name = take()
        if name in (")", "AND", "OR", "WITH") or not re.fullmatch(r"[A-Za-z0-9.+-]+", name):
            raise ValueError(expression)
        if words and words[0] == "WITH":
            take()
            name = f"{name} WITH {take()}"
        return name in allowed

    def both():
        result = one()
        while words and words[0] == "AND":
            take()
            result = one() and result
        return result

    def either():
        result = both()
        while words and words[0] == "OR":
            take()
            result = both() or result
        return result

    result = either()
    if words:
        raise ValueError(expression)
    return result


def check(lock, allowed, exceptions):
    """Problems of one parsed lock file, the number of packages, and the exceptions that were needed."""
    problems, needed, count = [], set(), 0
    for place, package in lock["packages"].items():
        if not place or package.get("link"):  # the project itself, or a folder of it
            continue
        count += 1
        name = package.get("name") or place.rpartition("node_modules/")[2]
        label = f"{name} {package.get('version')}"
        licence = package.get("license")
        if not isinstance(licence, str) or not licence.strip():
            problems.append(f"{label}: no licence named")
            continue
        try:
            fine = fits(licence, allowed)
        except ValueError:
            problems.append(f"{label}: cannot read the licence “{licence}”")
            continue
        if fine:
            continue
        if exceptions.get(name, ("",))[0] != licence:
            problems.append(f"{label}: {licence} is not allowed")
        elif not package.get("dev"):
            problems.append(f"{label}: {licence} is an exception for tools, but this package is shipped")
        else:
            needed.add(name)
    return problems, count, needed


def main(paths):
    allowed = set(tomllib.loads((ROOT / "deny.toml").read_text("utf-8"))["licenses"]["allow"])
    everything = not paths
    if everything:
        found = subprocess.run(["git", "ls-files", "*package-lock.json"], cwd=ROOT, capture_output=True, text=True, check=True)
        paths = [ROOT / line for line in found.stdout.splitlines()]
        if not paths:
            sys.exit("no lock file found")
    failed, used = False, set()
    for path in map(Path, paths):
        problems, count, needed = check(json.loads(path.read_text("utf-8")), allowed, EXCEPTIONS)
        used |= needed
        failed |= bool(problems)
        shown = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
        print(f"{shown}: {count} packages, {len(needed)} exceptions, {len(problems)} problems")
        for problem in problems:
            print(f"  {problem}")
    if everything:
        for name in sorted(EXCEPTIONS.keys() - used):
            print(f"the exception for {name} is not needed any more")
            failed = True
    sys.exit(failed)


if __name__ == "__main__":
    main(sys.argv[1:])
