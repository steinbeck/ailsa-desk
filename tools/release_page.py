#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The text of a release on GitHub, made from the notes the app shows before an update.

    python3 tools/release_page.py 0.2.0 > body.md

The app shows the notes as plain text, so changes/<version>.<language>.md holds no marks. A page on GitHub is easier to read with
headings. A short line that stands alone is one: followed by an empty line it opens a part, followed by a list a group in it.
"""

import re
import sys
from pathlib import Path

CHANGES = Path(__file__).resolve().parent.parent / "changes"
LONGEST = 60


def with_headings(text: str) -> str:
    lines = text.strip().split("\n")
    out = []
    for i, line in enumerate(lines):
        before = lines[i - 1] if i else ""
        after = lines[i + 1] if i + 1 < len(lines) else ""
        alone = before == "" and line != "" and len(line) <= LONGEST
        is_title = alone and not line.startswith("- ") and not re.search(r"[.!?:]$|https?://", line)
        if not is_title:
            out.append(line)
        elif after == "":
            out.append(f"## {line}")
        else:
            out += [f"**{line}**", ""]
    return "\n".join(out)


def page(version: str) -> str:
    english, german = ((CHANGES / f"{version}.{language}.md").read_text(encoding="utf-8") for language in ("en", "de"))
    return f"*Deutsche Fassung weiter unten.*\n\n{with_headings(english)}\n\n---\n\n# Deutsche Fassung\n\n{with_headings(german)}\n"


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.stdout.write(page(sys.argv[1]))
