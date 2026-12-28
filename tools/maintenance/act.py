#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Last step of maintenance: takes the assessment of the AI, throws out what is not allowed, and reports or carries out the rest.

    python3 tools/maintenance/act.py --material material.json --assessment assessment.json            # report only
    python3 tools/maintenance/act.py --material material.json --assessment assessment.json --apply    # labels and replies

The AI read texts of strangers, so its answer is not trusted either. This program decides by fixed rules what may happen: labels from a
list, and short replies without mentions, pictures or foreign links to items that were in the material. It closes nothing, changes no code
and merges nothing.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

REPOSITORY = "steinbeck/ailsa-desk"
MARK = "<!-- maintenance: claude -->"
SIGNED = (
    f"{MARK}\n*Written by Claude, an AI model, without a person looking at it first. If you want the maintainer to look at this, "
    "say so and it will be passed on.*\n\n"
)
AREAS = ("reading", "spectra", "elucidation", "engines", "prediction", "AI", "known compounds", "window", "output", "packages")
LABELS = {
    "bug", "enhancement", "file format", "documentation", "question", "duplicate", "accessibility", "needs reproduction", "needs data",
    "macOS", "Windows", "Linux", *(f"area: {a}" for a in AREAS),
}  # fmt: skip
PASSED_ON = "needs decision"
MOST_LABELS, MOST_REPLIES, MOST_REPLY = 5, 10, 1500
ALLOWED_LINKS = re.compile(
    r"https://(?:github\.com/steinbeck/ailsa-desk|steinbeck\.github\.io/ailsa-desk|nuzillard\.github\.io/LSD|nmrxiv\.org|zenodo\.org)(?:[/#?]|$)"
)


def fault_in(reply: str) -> str | None:
    """Why a reply must not be posted."""
    if len(reply) > MOST_REPLY:
        return "longer than allowed"
    if re.search(r"(?<![\w.`])@\w", reply):
        return "mentions somebody"
    if "<" in reply or "![" in reply:
        return "contains HTML or a picture"
    links = re.findall(r"(?:https?:)?//[^\s)\]>\"']+|www\.[^\s)\]>\"']+", reply)
    foreign = [link for link in links if not ALLOWED_LINKS.match(link)]
    return f"links to {foreign[0]}" if foreign else None


def plan(material: dict, assessment: dict) -> tuple[list[dict], list[str]]:
    """What is to be done for each item, and what was thrown out."""
    known = {i["number"]: i for i in material["items"]}
    open_issues = {i["number"] for i in material["open_issues"]}
    steps, refused, replies, seen = [], [], 0, set()
    for one in assessment["items"]:
        number = one["number"]
        if number not in known or number in seen:
            refused.append(f"#{number}: was not in the material, or comes twice")
            continue
        seen.add(number)
        there = known[number]
        labels = [name for name in one["labels"] if name in LABELS][:MOST_LABELS]
        if odd := [name for name in one["labels"] if name not in LABELS]:
            refused.append(f"#{number}: unknown labels {odd}")
        reply = (one["reply"] or "").strip()
        last = there["comments"][-1]["text"] if there["comments"] else ""
        if one["to_maintainer"]:
            labels.append(PASSED_ON)
            reply = ""
        elif reply and PASSED_ON in there["labels"]:
            refused.append(f"#{number}: no reply, it waits for the maintainer")
            reply = ""
        elif reply and (MARK in last or there["from_team"]):
            refused.append(f"#{number}: no reply, the last word is ours already")
            reply = ""
        elif reply and (fault := fault_in(reply)):
            refused.append(f"#{number}: no reply, it {fault}")
            reply = ""
        elif reply and replies >= MOST_REPLIES:
            refused.append(f"#{number}: no reply, enough for one run")
            reply = ""
        replies += bool(reply)
        same = one["duplicate_of"]
        steps.append({
            **one,
            "title": there["title"],
            "labels": [name for name in labels if name not in there["labels"]],
            "reply": reply or None,
            "duplicate_of": same if same in open_issues and same != number else None,
        })
    return steps, refused


def plain(text: str) -> str:
    """Text of the AI for a page on GitHub: no markup, no mentions."""
    return re.sub(r"([\\`*_\[\]<>|#@!])", r"\\\1", " ".join(text.split()))


def report(material: dict, assessment: dict, steps: list[dict], refused: list[str], applied: bool) -> str:
    out = ["# Maintenance", "", plain(assessment["overview"]), ""]
    out.append("Carried out:" if applied else "Nothing was carried out. This is what would happen:")
    out += ["", "| | Matter | Labels to add | Reply | For the maintainer | First step |", "|---|---|---|---|---|---|"]
    for s in steps:
        same = f" (same as #{s['duplicate_of']}?)" if s["duplicate_of"] else ""
        out.append(
            f"| #{s['number']} | {plain(s['summary'])}{same} | {', '.join(s['labels'])} | {plain(s['reply'] or '')} "
            f"| {plain(s['reason']) if s['to_maintainer'] else ''} | {plain(s['next_step'] or '')} |"
        )
    failed = material["failed_runs_of_main"]
    out += ["", "## Failed runs on main", "", *(f"- [{r['workflow']}, {r['at']}]({r['address']})" for r in failed)] if failed else []
    out += ["", "## Thrown out", "", *(f"- {plain(r)}" for r in refused)] if refused else []
    return "\n".join(out) + "\n"


def carry_out(steps: list[dict]) -> None:
    def send(path: str, content: dict) -> None:
        command = ["gh", "api", "--method", "POST", f"repos/{REPOSITORY}/issues/{path}", "--input", "-"]
        subprocess.run(command, input=json.dumps(content), text=True, encoding="utf-8", check=True, stdout=subprocess.DEVNULL)

    for step in steps:
        if step["labels"]:
            send(f"{step['number']}/labels", {"labels": step["labels"]})
        if step["reply"]:
            send(f"{step['number']}/comments", {"body": SIGNED + step["reply"]})


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--material", required=True, type=Path)
    parser.add_argument("--assessment", required=True, type=Path)
    parser.add_argument("--apply", action="store_true")
    given = parser.parse_args()
    material = json.loads(given.material.read_text("utf-8"))
    assessment = json.loads(given.assessment.read_text("utf-8"))
    steps, refused = plan(material, assessment)
    if given.apply:
        carry_out(steps)
    print(report(material, assessment, steps, refused, given.apply))
    return 0


if __name__ == "__main__":
    sys.exit(main())
