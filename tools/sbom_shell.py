#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""CycloneDX for the desktop shell, from `npm query '#electron' --json` on standard input: Electron is all it ships from npm."""

import json
import sys

[electron] = json.load(sys.stdin)
version = electron["version"]
json.dump(
    {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {"component": {"type": "application", "name": "ailsa-desk-shell"}},
        "components": [
            {
                "type": "framework",
                "name": "electron",
                "version": version,
                "purl": f"pkg:npm/electron@{version}",
                "licenses": [{"license": {"id": "MIT"}}],
                "description": "Contains Chromium, Node.js and FFmpeg; the full list is LICENSES.chromium.html in every package.",
            }
        ],
    },
    sys.stdout,
    indent=1,
)
