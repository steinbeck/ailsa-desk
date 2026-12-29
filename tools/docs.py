#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the documentation: links between the pages; every method and event of the core named on the page about the
protocol; every table and column of the project file on the page about the format.

    python3 tools/docs.py

Links to other places on the web are not followed here; the workflow of the website does that.
"""

import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "crates/desk-app/src"
PROTOCOL = ROOT / "docs/dev/protocol.md"
STORE = ROOT / "crates/desk-core/src/store.rs"
FORMAT = ROOT / "docs/project-format.md"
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


def compare(page: Path, what: str, code: set[str], named: set[str]) -> list[str]:
    here = page.relative_to(ROOT)
    return [f"{here}: the {what} {name} is missing" for name in sorted(code - named)] + [
        f"{here}: there is no {what} {name}" for name in sorted(named - code)
    ]


def protocol() -> list[str]:
    """Methods and events in the code and on the page."""
    methods: set[str] = set()
    for file in APP.rglob("*.rs"):
        text = file.read_text("utf-8").split("#[cfg(test)]")[0]
        # Files that answer requests are known by their signature.
        if not re.search(r"fn (?:handle|carry_out)\(app: &Arc<App>, method: &str", text):
            continue
        for arm in re.findall(r'^        ("[a-z_.]+"(?: \| "[a-z_.]+")*) =>', text, flags=re.M):
            methods |= set(re.findall(r'"([^"]+)"', arm))
        for known in re.findall(r"const METHODS: [^=]+=\s*&\[([^\]]*)\]", text):
            methods |= set(re.findall(r'"([^"]+)"', known))
    events = re.search(r"pub enum Event \{(.*?)^\}", (APP / "app.rs").read_text("utf-8"), flags=re.M | re.S)
    if len(methods) < 40 or not events:
        return ["tools/docs.py no longer finds methods and events in the code; adapt it"]
    # Events marked `#[serde(skip)]` stay inside the core.
    sent = re.sub(r"#\[serde\(skip\)\]\s*(?:#\[[^\]]*\]\s*)*\w+(?:\([^)]*(?:\([^)]*\))?[^)]*\))?,", "", events[1])
    names = re.findall(r"^    ([A-Z]\w+)", sent, flags=re.M)
    told = {re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower() for name in names}

    text = PROTOCOL.read_text("utf-8")
    middle, end = text.index("## Events"), text.index("## Trying it out")

    def first_cells(part: str) -> set[str]:
        cells = re.findall(r"^\| (`[^|]+) \|", part, flags=re.M)
        return {name for cell in cells for name in re.findall(r"`([^`]+)`", cell)}

    return compare(PROTOCOL, "method", methods, first_cells(text[text.index("## Methods") : middle])) + compare(
        PROTOCOL, "event", told, first_cells(text[middle:end])
    )


def tables(text: str) -> set[str]:
    """`table.column` of every table created in a text."""
    found = set()
    for name, body in re.findall(r"CREATE TABLE (?:IF NOT EXISTS )?(\w+)\s*\(((?:[^()]|\([^()]*\))*)\)", text):
        columns = re.sub(r"\([^()]*\)", "", body).split(",")
        found |= {f"{name}.{c.split()[0]}" for c in columns if c.split() and not c.split()[0].isupper()}
    return found


def project_file() -> list[str]:
    return compare(FORMAT, "column", tables(STORE.read_text("utf-8")), tables(FORMAT.read_text("utf-8")))


def decisions() -> list[str]:
    """Branches made side by side take the same number for different decisions; nothing in a merge notices."""
    numbers = re.findall(r"^\*\*(D-\d+)", (ROOT / "docs/DECISIONS.md").read_text("utf-8"), re.MULTILINE)
    return [f"docs/DECISIONS.md: {n} stands for two decisions" for n in sorted({n for n in numbers if numbers.count(n) > 1})]


def main() -> int:
    problems = broken_links() + protocol() + project_file() + decisions()
    if AGENTS.is_file() and (lines := len(AGENTS.read_text("utf-8").splitlines())) >= 200:
        problems.append(f"CLAUDE.md has {lines} lines; it has to stay below 200")
    print("\n".join(problems) or f"{len(pages())} pages, all links lead somewhere; methods, events and project file are described")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
