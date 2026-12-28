#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The version is written in several files, because each tool reads its own. This keeps them equal.

    python3 tools/version.py                 say it, or fail if the files disagree
    python3 tools/version.py --is 0.2.0      fail unless all say this
    python3 tools/version.py --set 0.2.0     write it everywhere
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
JSON = re.compile(r'(?m)^(  "version": ")([^"]+)(")')
LOCK = re.compile(r'(\A\{\s*"name": "[^"]+",\s*"version": ")([^"]+)(")')
LOCK_ROOT = re.compile(r'("packages": \{\s*"": \{\s*"name": "[^"]+",\s*"version": ")([^"]+)(")')
PLACES = [
    ("Cargo.toml", re.compile(r'(\[workspace\.package\]\s*version = ")([^"]+)(")')),
    ("CITATION.cff", re.compile(r"(?m)(^version: )(\S+)($)")),
    ("ui/package.json", JSON),
    ("ui/package-lock.json", LOCK),
    ("ui/package-lock.json", LOCK_ROOT),
    ("desktop/package.json", JSON),
    ("desktop/package-lock.json", LOCK),
    ("desktop/package-lock.json", LOCK_ROOT),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--is", dest="wanted")
    parser.add_argument("--set", dest="new")
    given = parser.parse_args()
    if given.new and not re.fullmatch(r"\d+\.\d+\.\d+", given.new):
        sys.exit("a version has three numbers")
    found = {}
    for name, pattern in PLACES:
        path = ROOT / name
        text = path.read_text("utf-8")
        match = pattern.search(text)
        if not match:
            sys.exit(f"{name}: no version found")
        if given.new:
            path.write_text(text[: match.start(2)] + given.new + text[match.end(2) :], "utf-8", newline="\n")
        found.setdefault(given.new or match[2], []).append(name)
    if given.new:
        print(f"{given.new}; now run `cargo check` once, so that Cargo.lock follows")
        return
    if len(found) > 1:
        sys.exit("the files disagree: " + "; ".join(f"{v} in {', '.join(n)}" for v, n in found.items()))
    version = next(iter(found))
    if given.wanted and version != given.wanted:
        sys.exit(f"the files say {version}, not {given.wanted}")
    print(version)


if __name__ == "__main__":
    main()
