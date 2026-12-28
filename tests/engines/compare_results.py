#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Compare the results of check_engines.py from several systems: every fact must be the same everywhere."""
import json
import sys
from pathlib import Path


def main(paths):
    results = {Path(p).stem.removeprefix("results-"): json.loads(Path(p).read_text(encoding="utf-8")) for p in paths}
    if len(results) < 2:
        raise SystemExit("need at least two results")
    names = sorted(set().union(*(r["facts"] for r in results.values())))
    different = 0
    for name in names:
        # The upstream reference build has neither Surge nor a skeleton library; everything else must be there.
        optional = name.startswith(("Surge", "SKEL"))
        values = {s: r["facts"].get(name, "missing") for s, r in results.items() if name in r["facts"] or not optional}
        if len({json.dumps(v) for v in values.values()}) > 1:
            different += 1
            print(f"DIFFERENT  {name}")
            for system, value in values.items():
                print(f"    {system}: {value}")
    print(f"{len(names)} facts compared on {', '.join(results)}: {different} differ\n")
    width = max(len(n) for r in results.values() for n in r["measured"])
    print("Measured".ljust(width), *(s.ljust(28) for s in results))
    for name in next(iter(results.values()))["measured"]:
        if not name.endswith(": output"):
            print(name.ljust(width), *(str(r["measured"].get(name, "-"))[:80].ljust(28) for r in results.values()))
    return 1 if different or any(r["failures"] for r in results.values()) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
