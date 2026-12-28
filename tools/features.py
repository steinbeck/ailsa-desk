#!/usr/bin/env python3
"""Reads features.json: `summary` prints the state, `check` guards the rules of the list.

Rules: ids are unique; no entry disappears or is reworded without a word in docs/DECISIONS.md; an entry that passes says
where the evidence is.
"""

import argparse
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FILE = ROOT / "features.json"


def load(text: str) -> list[dict]:
    return json.loads(text)["features"]


def at(revision: str, path: str) -> str | None:
    result = subprocess.run(
        ["git", "-C", str(ROOT), "show", f"{revision}:{path}"], capture_output=True, text=True, encoding="utf-8"
    )
    return result.stdout if result.returncode == 0 else None


def summary(features: list[dict]) -> None:
    total, passed = Counter(), Counter()
    for feature in features:
        area = feature["id"].split("-")[0]
        total[area] += 1
        passed[area] += feature["passes"] is True
    for area in total:
        print(f"{area:10} {passed[area]:3} of {total[area]:3}")
    print(f"{'all':10} {sum(passed.values()):3} of {sum(total.values()):3}")
    for feature in features:
        if feature["passes"] is not True:
            print(f"  open: {feature['id']:12} {feature['title']}" + (f" (known gap: {feature['gap']})" if feature.get("gap") else ""))


def check(features: list[dict], base: str | None) -> list[str]:
    problems = []
    ids = Counter(f["id"] for f in features)
    problems += [f"{i} appears {n} times" for i, n in ids.items() if n > 1]
    for feature in features:
        if not isinstance(feature["passes"], bool):
            problems.append(f"{feature['id']}: 'passes' must be true or false")
        if feature["passes"] is True and not feature["evidence"].strip():
            problems.append(f"{feature['id']} passes without evidence")
    before = at(base, "features.json") if base else None
    if before is None:
        return problems
    decisions_changed = at(base, "docs/DECISIONS.md") != (ROOT / "docs/DECISIONS.md").read_text(encoding="utf-8")
    now = {f["id"]: f for f in features}
    for old in load(before):
        new = now.get(old["id"])
        if new is None:
            problems.append(f"{old['id']} was removed; entries are never removed")
        elif any(new[k] != old[k] for k in ("title", "behaviour", "check")) and not decisions_changed:
            problems.append(f"{old['id']} was reworded without a reason in docs/DECISIONS.md")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["summary", "check"])
    parser.add_argument("--base", help="revision to compare with")
    args = parser.parse_args()
    features = load(FILE.read_text(encoding="utf-8"))
    if args.action == "summary":
        summary(features)
        return 0
    problems = check(features, args.base)
    print("\n".join(problems) or f"{len(features)} entries, in order")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
