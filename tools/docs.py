#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the documentation: links between the pages, and that the page about the protocol names every method.

    python3 tools/docs.py

Links to other places on the web are not followed here; the workflow of the website does that.
"""

import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
RPC = [ROOT / "crates/desk-app/src" / name for name in ("rpc.rs", "spectra_rpc.rs", "conditions_rpc.rs", "lookup/mod.rs")]
PROTOCOL = ROOT / "docs/dev/protocol.md"
AGENTS = ROOT / "CLAUDE.md"


def pages() -> list[Path]:
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.md"],
        cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True,
    ).stdout
    # Sample data are other people's texts.
    names = (n for n in listed.split("\0") if n and "/tests/data/" not in n)
    return [ROOT / n for n in names if (ROOT / n).is_file()]


def without_code(text: str) -> str:
    text = re.sub(r"^(```|~~~).*?^\1", "", text, flags=re.M | re.S)
    return re.sub(r"(`+)(?!`).+?\1", "", text)


def anchors(page: Path) -> set[str]:
    """Names of the headings as GitHub makes them."""
    text = re.sub(r"^(```|~~~).*?^\1", "", page.read_text("utf-8"), flags=re.M | re.S)
    found: set[str] = set()
    for heading in re.findall(r"^#{1,6} +(.+?) *#*$", text, flags=re.M):
        plain = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading).replace("`", "")
        name = re.sub(r"[^\w\- ]", "", plain.strip().lower()).replace(" ", "-")
        count = 0
        unique = name
        while unique in found:
            count += 1
            unique = f"{name}-{count}"
        found.add(unique)
    return found | set(re.findall(r'<a (?:id|name)="([^"]+)"', text))


def links(page: Path) -> list[str]:
    text = without_code(page.read_text("utf-8"))
    inline = re.findall(r"\]\(\s*<?((?:[^()\s<>]|\([^()\s]*\))+)>?(?:\s+\"[^\"]*\")?\s*\)", text)
    named = re.findall(r"^\[[^\]]+\]:\s+(\S+)", text, flags=re.M)
    html = re.findall(r'(?:href|src|srcset)="([^"]+)"', text)
    return inline + named + html


def broken_links() -> list[str]:
    problems = []
    for page in pages():
        here = page.relative_to(ROOT)
        # Pages of the help have links of their own kind, which the interface checks.
        if here.as_posix().startswith("docs/help/"):
            continue
        for link in links(page):
            if re.match(r"[a-z][a-z0-9+.-]*:", link):
                continue
            path, _, anchor = link.partition("#")
            target = (page.parent / unquote(path)).resolve() if path else page
            if not target.exists():
                problems.append(f"{here}: {link} leads nowhere")
            elif anchor and target.suffix == ".md" and anchor not in anchors(target):
                problems.append(f"{here}: {link}: no such heading")
    return problems


def protocol() -> list[str]:
    """Methods in the code and on the page."""
    code: set[str] = set()
    for file in RPC:
        text = file.read_text("utf-8").split("#[cfg(test)]")[0]
        code |= set(re.findall(r'^        "([a-z_]+(?:\.[a-z_]+)?)" =>', text, flags=re.M))
        for known in re.findall(r"const METHODS: [^=]+=\s*&\[([^\]]*)\]", text):
            code |= set(re.findall(r'"([^"]+)"', known))
    text = PROTOCOL.read_text("utf-8")
    methods = text[text.index("## Methods") : text.index("## Events")]
    page: set[str] = set()
    for cell in re.findall(r"^\| (`[^|]+) \|", methods, flags=re.M):
        page |= set(re.findall(r"`([^`]+)`", cell))
    if len(code) < 30:
        return [f"only {len(code)} methods found in the code: has the shape of rpc.rs changed? Adapt tools/docs.py"]
    here = PROTOCOL.relative_to(ROOT)
    return [f"{here}: the method {m} is missing" for m in sorted(code - page)] + [
        f"{here}: there is no method {m}" for m in sorted(page - code)
    ]


def main() -> int:
    problems = broken_links() + protocol()
    if AGENTS.is_file() and (lines := len(AGENTS.read_text("utf-8").splitlines())) >= 200:
        problems.append(f"CLAUDE.md has {lines} lines; it has to stay below 200")
    print("\n".join(problems) or f"{len(pages())} pages, all links lead somewhere, all methods are described")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
