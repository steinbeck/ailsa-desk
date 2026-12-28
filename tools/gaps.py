#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The known gaps stand in one file, changes/known-gaps.json, and are shown in four: README, changelog, and the notes of the
release in both languages, which the app shows before an update. This keeps them equal.

    python3 tools/gaps.py            fails if a place differs (CI)
    python3 tools/gaps.py --write    writes the list into every place
"""

import argparse
import json
import re
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "changes/known-gaps.json"
ISSUES = "https://github.com/steinbeck/ailsa-desk/issues"
BEGIN, END = "<!-- known gaps: begin, from changes/known-gaps.json -->", "<!-- known gaps: end -->"


def version() -> str:
    return re.search(r'\[workspace\.package\]\s*version = "([^"]+)"', (ROOT / "Cargo.toml").read_text("utf-8"))[1]


def marked(gaps: list[dict]) -> str:
    """Markdown for README and changelog: links to the issues, lines of a readable length."""
    lines = []
    for gap in gaps:
        text = re.sub(r"(https://\S+)", r"<\1>", gap["en"])
        if gap.get("issue"):
            text += f" ([#{gap['issue']}]({ISSUES}/{gap['issue']}))"
        lines.append(textwrap.fill(text, 128, initial_indent="- ", subsequent_indent="  ", break_long_words=False, break_on_hyphens=False))
    return "\n".join(lines)


def places(gaps: list[dict]) -> list[tuple[Path, str]]:
    """Every file with the text it should have."""
    found = []
    for name in ("README.md", "CHANGELOG.md"):
        path = ROOT / name
        text = path.read_text("utf-8")
        if text.count(BEGIN) != 1 or text.count(END) != 1:
            sys.exit(f"{name}: the marks around the known gaps are missing")
        before, rest = text.split(BEGIN)
        found.append((path, f"{before}{BEGIN}\n{marked(gaps)}\n{END}{rest.split(END)[1]}"))
    for language, heading in (("en", "Known gaps"), ("de", "Bekannte Lücken")):
        path = ROOT / f"changes/{version()}.{language}.md"
        text = path.read_text("utf-8")
        # Plain text without marks: the app shows it as it is. The list ends with the first line that is no entry.
        part = re.compile(rf"^{heading}\n\n(?:- .*\n)*", flags=re.M)
        if len(part.findall(text)) != 1:
            sys.exit(f"{path.name}: the heading '{heading}' is missing")
        entries = "".join(f"- {gap[language]}\n" for gap in gaps)
        found.append((path, part.sub(lambda _: f"{heading}\n\n{entries}", text)))
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--write", action="store_true")
    write = parser.parse_args().write
    gaps = json.loads(SOURCE.read_text("utf-8"))["gaps"]
    for gap in gaps:
        if not gap.get("en", "").strip() or not gap.get("de", "").strip() or "\n" in gap["en"] + gap["de"]:
            sys.exit(f"every gap needs one line in English and one in German: {gap}")
    different = [(path, text) for path, text in places(gaps) if path.read_text("utf-8") != text]
    for path, text in different:
        if write:
            path.write_text(text, "utf-8")
        print(f"{path.relative_to(ROOT)}: {'written' if write else 'differs from changes/known-gaps.json; run tools/gaps.py --write'}")
    if not different:
        print(f"{len(gaps)} known gaps, the same in all places")
    return bool(different) and not write


if __name__ == "__main__":
    sys.exit(main())
