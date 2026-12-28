#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""CycloneDX for what no package manager knows: the engines, the chemistry runtime and the shell.

    python3 tools/sbom_programs.py licences.json VERSION > programs.cdx.json

`licences.json` is the list that tools/licences.py makes when the app is packed, so this describes what is in the package and
nothing has to be kept twice. Crates and the packages of the interface have lists of their own, made by their tools.
"""

import json
import sys

PARTS = ("engines", "chemistry", "shell")


def component(entry):
    found = {"type": "application" if entry["part"] == "engines" else "library", "name": entry["name"]}
    if entry["version"]:
        found["version"] = entry["version"]
    found["licenses"] = [{"expression": entry["licence"]}]
    if entry["home"]:
        found["externalReferences"] = [{"type": "website", "url": entry["home"]}]
    if entry["name"] == "Electron":
        found["purl"] = f"pkg:npm/electron@{entry['version']}"
        found["description"] = "Contains several hundred components; the full list is LICENSES.chromium.html in every package."
    return found


def main(path, version):
    with open(path, encoding="utf-8") as file:
        entries = [c for c in json.load(file)["components"] if c["part"] in PARTS]
    for part in PARTS:
        if not any(c["part"] == part for c in entries):
            sys.exit(f"{path} names nothing of the part {part}: was it made without the packed app?")
    json.dump(
        {
            "bomFormat": "CycloneDX",
            "specVersion": "1.5",
            "version": 1,
            "metadata": {"component": {"type": "application", "name": "ailsa-desk", "version": version}},
            "components": [component(c) for c in entries],
        },
        sys.stdout,
        indent=1,
        ensure_ascii=False,
    )


if __name__ == "__main__":
    main(*sys.argv[1:])
