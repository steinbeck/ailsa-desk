#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""First step of maintenance: collects what is new in issues, pull requests and CI into one file. No AI, only reading.

    python3 tools/maintenance/collect.py --since 2026-12-21T00:00:00Z --out material.json

Uses `gh`. What people wrote is copied as it is, shortened, and marked as text from outside. Vulnerabilities reported in private and
alerts about packages are left out on purpose: they are for the maintainer.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

REPOSITORY = "steinbeck/ailsa-desk"
MOST_ITEMS = 40
MOST_TEXT = 6000
MOST_COMMENTS = 12


def gh(path: str) -> object:
    result = subprocess.run(["gh", "api", path], capture_output=True, text=True, encoding="utf-8", check=True)
    return json.loads(result.stdout)


def short(text: str | None) -> str:
    text = text or ""
    return text if len(text) <= MOST_TEXT else text[:MOST_TEXT] + f"\n[{len(text) - MOST_TEXT} more characters left out]"


def item(raw: dict, comments: list[dict]) -> dict:
    return {
        "number": raw["number"],
        "kind": "pull request" if "pull_request" in raw else "issue",
        "state": raw["state"],
        "title": short(raw["title"])[:300],
        "from": raw["user"]["login"],
        "from_team": raw["author_association"] in ("OWNER", "MEMBER", "COLLABORATOR"),
        "labels": [label["name"] for label in raw["labels"]],
        "created": raw["created_at"],
        "updated": raw["updated_at"],
        "text": short(raw["body"]),
        "comments": [
            {"from": c["user"]["login"], "at": c["created_at"], "text": short(c["body"])} for c in comments[-MOST_COMMENTS:]
        ],
    }


def collect(since: str, ask=gh) -> dict:
    base = f"repos/{REPOSITORY}"
    raw = ask(f"{base}/issues?state=open&since={since}&sort=updated&direction=desc&per_page={MOST_ITEMS}")
    items = []
    for one in raw:
        # Updates of packages are handled by CI, not read by an AI.
        if one["user"]["login"].startswith("dependabot"):
            continue
        comments = ask(f"{base}/issues/{one['number']}/comments?per_page=100") if one["comments"] else []
        items.append(item(one, comments))
    runs = ask(f"{base}/actions/runs?branch=main&status=completed&created=>={since}&per_page=50")["workflow_runs"]
    failed = [
        {"workflow": r["name"], "at": r["created_at"], "commit": r["head_sha"][:10], "address": r["html_url"]}
        for r in runs
        if r["conclusion"] in ("failure", "timed_out")
    ]
    others = ask(f"{base}/issues?state=open&per_page=100")
    known = [{"number": o["number"], "title": o["title"][:200]} for o in others if "pull_request" not in o]
    return {"since": since, "items": items, "failed_runs_of_main": failed, "open_issues": known}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--since", required=True)
    parser.add_argument("--out", required=True, type=Path)
    given = parser.parse_args()
    material = collect(given.since)
    given.out.write_text(json.dumps(material, ensure_ascii=False, indent=1), "utf-8")
    print(f"{len(material['items'])} items, {len(material['failed_runs_of_main'])} failed runs since {given.since}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
