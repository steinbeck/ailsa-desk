#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Builds the website from the documents of this repository.

    pip install --require-hashes -r site/requirements.txt
    python3 site/build.py dist/site

The pages are the same files people read on GitHub and in the help of the app; nothing is written twice. What is added here is the
start page (home.html), the frame and the style. The result is plain HTML without scripts, cookies or anything from other
servers. A link that leads nowhere stops the build.
"""

import html
import re
import shutil
import sys
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from posixpath import normpath, relpath
from urllib.parse import unquote

from markdown_it import MarkdownIt

ROOT = Path(__file__).resolve().parent.parent
HERE = ROOT / "site"
SOURCE = "https://github.com/steinbeck/ailsa-desk"
ADDRESS = "https://steinbeck.github.io/ailsa-desk/"

# Section, file in the repository, address on the site. Files below docs/dev that are not named here follow in the order of
# their titles.
USE = [("docs/install.md", "install"), ("docs/first-structure.md", "first-structure"), ("docs/file-formats.md", "file-formats"), ("docs/project-format.md", "project-format")]
DEVELOP = [
    ("docs/dev/README.md", "develop"),
    ("CONTRIBUTING.md", "develop/contributing"),
    ("docs/ARCHITECTURE.md", "develop/architecture"),
    ("docs/dev/protocol.md", "develop/protocol"),
    ("docs/dev/commands.md", "develop/commands"),
    ("python/PROTOCOL.md", "develop/chemistry-service"),
]
DEVELOP_LAST = [
    ("docs/DECISIONS.md", "develop/decisions"),
    ("docs/PLAN.md", "develop/plan"),
    ("docs/BLIND-TEST.md", "develop/blind-test"),
]
PROJECT = [
    ("ROADMAP.md", "project/roadmap"),
    ("docs/ACCEPTANCE.md", "project/acceptance"),
    ("CHANGELOG.md", "project/changelog"),
    ("SUPPORT.md", "project/support"),
    ("SECURITY.md", "project/security"),
    ("CODE_OF_CONDUCT.md", "project/conduct"),
]
# Among the articles of the help in that language, right after the first; the site has German pages nowhere else.
TRANSLATED = {"de": [("docs/first-structure.de.md", "help/de/first-structure")]}
LANGUAGES = {"en": "English", "de": "Deutsch"}
HELP = {"en": "help", "de": "help/de"}
WORDS = {
    "en": {"pages": "Pages", "here": "On this page", "source": "This page on GitHub", "table": "Table"},
    "de": {"pages": "Seiten", "here": "Auf dieser Seite", "source": "Diese Seite auf GitHub", "table": "Tabelle"},
}


@dataclass
class Page:
    source: str
    address: str  # folder below the root of the site, without slashes at the ends
    section: str
    language: str = "en"
    title: str = ""
    order: float = 0
    text: str = ""
    headings: list[tuple[int, str, str]] = field(default_factory=list)
    body: str = ""


def slug(text: str, taken: set[str]) -> str:
    """The name GitHub gives a heading, so that links work in both places."""
    name = re.sub(r"[^\w\- ]", "", text.strip().lower()).replace(" ", "-")
    unique, n = name, 0
    while unique in taken:
        n += 1
        unique = f"{name}-{n}"
    taken.add(unique)
    return unique


def load(source: str, address: str, section: str, language: str = "en") -> Page:
    page = Page(source, address, section, language)
    text = (ROOT / source).read_text("utf-8")
    head = re.match(r"---\n(.*?)\n---\n", text, flags=re.S)
    if head:
        facts = dict(line.split(":", 1) for line in head[1].splitlines() if ":" in line)
        page.title, page.order = facts["title"].strip(), float(facts.get("order", 99))
        text = text[head.end() :]
    else:
        first = re.search(r"^# +(.+)$", text, flags=re.M)
        if not first:
            sys.exit(f"{source} has no title")
        page.title = first[1].strip()
        text = text[: first.start()] + text[first.end() :]
    page.text = text
    return page


def collect() -> list[Page]:
    pages = [load(*entry, "use") for entry in USE]
    for language, folder in HELP.items():
        files = sorted((ROOT / "docs/help" / language).glob("*.md"))
        articles = [load(f.relative_to(ROOT).as_posix(), f"{folder}/{f.stem}", "help", language) for f in files]
        articles.sort(key=lambda p: (p.order, p.title))
        if articles:
            # The first article is what one sees when opening the help.
            articles[0].address = folder
            articles[1:1] = [load(*entry, "help", language) for entry in TRANSLATED.get(language, [])]
        pages += articles
    named = {source for source, _ in DEVELOP}
    rest = [f for f in sorted((ROOT / "docs/dev").glob("*.md")) if f.relative_to(ROOT).as_posix() not in named]
    more = [load(f.relative_to(ROOT).as_posix(), f"develop/{f.stem}", "develop") for f in rest]
    more.sort(key=lambda p: p.title.lower())
    pages += [load(*entry, "develop") for entry in DEVELOP] + more + [load(*entry, "develop") for entry in DEVELOP_LAST]
    return pages + [load(*entry, "project") for entry in PROJECT]


def readable_table(match: re.Match[str]) -> str:
    """A table as a screen reader needs it: no empty headers, and rows named by their first cell where the corner is empty."""
    table = match[0]
    head, body = table.split("</thead>", 1) if "</thead>" in table else ("", table)
    cells = re.findall(r"<th\b[^>]*>(.*?)</th>", head, flags=re.S)
    if cells and not cells[0]:
        body = re.sub(r"<tr>\n<td([^>]*)>(.*?)</td>", r'<tr>\n<th scope="row"\1>\2</th>', body, flags=re.S)
    if not any(cells):
        return "<table>\n" + body.lstrip()
    head = re.sub(r"<th\b[^>]*></th>", "<td></td>", head)
    head = re.sub(r"<th\b", '<th scope="col"', head)
    return head + "</thead>" + body


def way(start: str, target: str) -> str:
    """Relative address from one page to another, so that the site works in any folder."""
    path = relpath(target or ".", start or ".")
    return "./" if path == "." else path + "/"


class Writer:
    def __init__(self, pages: list[Page], out: Path):
        self.pages, self.out = pages, out
        self.by_source = {p.source: p for p in pages}
        self.markdown = MarkdownIt("commonmark", {"html": True}).enable(["table", "strikethrough"])
        self.files: dict[str, str] = {}
        self.problems: list[str] = []

    def asset(self, source: str) -> str:
        """Address of a file that is copied to the site."""
        name = PurePosixPath(source).name
        if self.files.setdefault(name, source) != source:
            sys.exit(f"two files are called {name}")
        return f"files/{name}"

    def link(self, page: Page, target: str) -> str | None:
        """Where a link of a document leads on the site; None for the links of the help that start an action."""
        if target.startswith("action:"):
            return None
        if re.match(r"[a-z][a-z0-9+.-]*:", target):
            return target
        path, _, anchor = target.partition("#")
        end = f"#{anchor}" if anchor else ""
        if not path:
            return end
        source = normpath((PurePosixPath(page.source).parent / unquote(path)).as_posix())
        other = self.by_source.get(source)
        if other:
            if anchor and anchor not in {name for _, name, _ in other.headings}:
                self.problems.append(f"{page.source}: {target}: no such heading")
            return way(page.address, other.address) + end
        place = ROOT / source
        if not place.exists():
            self.problems.append(f"{page.source}: {target} leads nowhere")
        return f"{SOURCE}/{'tree' if place.is_dir() else 'blob'}/main/{source}{end}"

    def image(self, page: Page, target: str) -> str:
        source = normpath((PurePosixPath(page.source).parent / unquote(target)).as_posix())
        if not (ROOT / source).is_file():
            self.problems.append(f"{page.source}: there is no picture {target}")
        if source.endswith("-light.webp"):
            self.asset(source.replace("-light.webp", "-dark.webp"))
        return way(page.address, "") + self.asset(source)

    @staticmethod
    def both(match: re.Match[str]) -> str:
        """A picture of the app in the colours the reader has chosen. On GitHub the light one is shown."""
        dark = f'<source media="(prefers-color-scheme: dark)" srcset="{match[2]}-dark.webp">'
        return f'<picture class="shot">{dark}{match[1]} width="2560" height="1600" loading="lazy"></picture>'

    def headings(self, page: Page) -> None:
        taken: set[str] = set()
        tokens = self.markdown.parse(page.text)
        for token, inline in zip(tokens, tokens[1:]):
            if token.type == "heading_open":
                text = "".join(t.content for t in inline.children or [] if t.type in ("text", "code_inline"))
                page.headings.append((int(token.tag[1]), slug(text, taken), text))

    def render(self, page: Page) -> None:
        tokens = self.markdown.parse(page.text)
        names = iter(page.headings)
        for token in tokens:
            if token.type == "heading_open":
                token.attrSet("id", next(names)[1])
            closed: list[bool] = []
            for child in token.children or []:
                if child.type == "image":
                    child.attrs["src"] = self.image(page, str(child.attrs["src"]))
                elif child.type == "link_open":
                    target = self.link(page, str(child.attrs["href"]))
                    closed.append(target is None)
                    if target is None:
                        # The words of an action are the words on a button of the app.
                        child.tag, child.attrs = "b", {}
                    else:
                        child.attrs["href"] = target
                elif child.type == "link_close" and closed.pop():
                    child.tag = "b"
        body = self.markdown.renderer.render(tokens, self.markdown.options, {})
        body = re.sub(r"<table>.*?</table>", readable_table, body, flags=re.S)
        body = re.sub(r'<p>(<img src="([^"]*)-light\.webp"[^>]*?) */?></p>', self.both, body)
        # Wide tables scroll in themselves, reachable by keyboard; the page never does.
        frame = f'<div class="wide" role="group" aria-label="{WORDS[page.language]["table"]}" tabindex="0"><table>'
        body = body.replace("<table>", frame).replace("</table>", "</table></div>")
        page.body = body.replace("<pre>", '<pre tabindex="0">')

    def frame(self, address: str, title: str, content: str, language: str = "en", section: str = "", about: str = "") -> str:
        def nav(text: str, target: str, of: str) -> str:
            here = ' aria-current="true"' if of == ("first" if address.endswith("first-structure") else section) else ""
            return f'<a href="{way(address, target)}"{here}>{text}</a>'

        links = [nav("Install", "install", "use"), nav("First structure", "first-structure", "first"), nav("Help", "help", "help"), nav("Develop", "develop", "develop")]
        links += [nav("Project", "project/roadmap", "project"), f'<a href="{SOURCE}">GitHub</a>']
        template = (HERE / "frame.html").read_text("utf-8")
        values = {
            "language": language,
            "title": html.escape(title if title == "Ailsa-Desk" else f"{title} · Ailsa-Desk"),
            "about": html.escape(about or "Free desktop app for structure elucidation from NMR data."),
            "address": ADDRESS + (address + "/" if address else ""),
            "root": way(address, ""),
            "navigation": "\n        ".join(links),
            "content": content,
            "source": SOURCE,
            "picture": ADDRESS + self.asset("docs/images/social.png"),
        }
        return re.sub(r"\{\{(\w+)\}\}", lambda m: values[m[1]], template)

    def document(self, page: Page) -> str:
        words = WORDS[page.language]
        same = [p for p in self.pages if p.section == page.section and p.language == page.language]
        items = []
        for other in same:
            here = ' aria-current="page"' if other is page else ""
            items.append(f'<li><a href="{way(page.address, other.address)}"{here}>{html.escape(other.title)}</a></li>')
        side = "\n".join(items)
        top = [(name, text) for level, name, text in page.headings if level == 2]
        contents = ""
        if len(top) > 2:
            entries = "\n".join(f'<li><a href="#{name}">{html.escape(text)}</a></li>' for name, text in top)
            contents = f'<nav class="contents" aria-labelledby="here"><h2 id="here">{words["here"]}</h2><ol>{entries}</ol></nav>'
        other_language = ""
        if page.section in ("help", "use"):
            for code, name in LANGUAGES.items():
                # `help/en/a.md` and `help/de/a.md`, or `a.md` and `a.de.md`.
                plain = page.source.removesuffix(f".{page.language}.md").removesuffix(".md")
                twin = self.by_source.get(page.source.replace(f"/help/{page.language}/", f"/help/{code}/"))
                if twin is page or not twin:
                    twin = self.by_source.get(f"{plain}.md" if code == "en" else f"{plain}.{code}.md")
                if code != page.language and twin:
                    place = way(page.address, twin.address)
                    other_language = f'<p class="language"><a href="{place}" lang="{code}" hreflang="{code}">{name}</a></p>'
        return f"""<div class="document">
<nav class="pages" aria-label="{words['pages']}">{other_language}<ul>{side}</ul></nav>
<main id="content" class="text">
<h1>{html.escape(page.title)}</h1>
{page.body}
<p class="source"><a href="{SOURCE}/blob/main/{page.source}">{words['source']}</a></p>
</main>
{contents}
</div>"""

    def home(self) -> str:
        chart = (ROOT / "docs/images/chart.svg").read_text("utf-8")
        # Title and legend stand beside the drawing as text; the colours follow light and dark.
        chart = re.sub(r'<title>.*?</title>|<rect width="100%"[^>]*/>|<g id="legend">.*?</g>', "", chart, flags=re.S)
        chart = re.sub(r'<text x="[\d.]+" y="25".*?</text>', "", chart)
        colours = {"#0d5876": "sea", "#9c1f68": "mark", "#47606c": "ink-soft", "#7d9099": "rule-strong", "#14242c": "ink", "#d3e8ef": "shallow"}
        for value, name in colours.items():
            chart = chart.replace(f'"{value}"', f'"var(--{name})"')
        if left := set(re.findall(r'"#[0-9a-f]{6}"', chart)):
            sys.exit(f"colours in chart.svg without a name: {left}")
        chart = re.sub(r'font-family="[^"]*"', "", chart)
        chart = re.sub(r'<svg [^>]*>', '<svg viewBox="12 32 1216 372" aria-hidden="true" focusable="false">', chart, count=1)

        def picture(match: re.Match[str]) -> str:
            name, words = match[1], html.escape(match[2])
            light, dark = (self.asset(f"docs/images/{name}-{mode}.webp") for mode in ("light", "dark"))
            return (
                f'<picture><source media="(prefers-color-scheme: dark)" srcset="{dark}">'
                f'<img src="{light}" alt="{words}" width="2560" height="1600" loading="lazy"></picture>'
            )

        text = (HERE / "home.html").read_text("utf-8").replace("{{chart}}", chart).replace("{{source}}", SOURCE)
        text = re.sub(r"<!-- picture: ([\w-]+) \| (.*?) -->", picture, text, flags=re.S)
        for target in re.findall(r'href="([^":#]+)/"', text):
            if target not in {p.address for p in self.pages}:
                self.problems.append(f"home.html: {target} is no page")
        return text

    def write(self) -> None:
        for page in self.pages:
            self.headings(page)
        for page in self.pages:
            self.render(page)
        results = {"": self.frame("", "Ailsa-Desk", self.home())}
        for page in self.pages:
            results[page.address] = self.frame(page.address, page.title, self.document(page), page.language, page.section, page.title)
        if self.problems:
            sys.exit("\n".join(self.problems))
        self.out.mkdir(parents=True, exist_ok=True)
        for address, text in results.items():
            place = self.out / address / "index.html"
            place.parent.mkdir(parents=True, exist_ok=True)
            place.write_text(text, "utf-8")
        missing = self.frame("", "Not found", '<main id="content" class="text alone"><h1>There is no such page</h1>'
                             '<p>It may have moved. <a href="./">Start page</a></p></main>')
        # GitHub shows this page at any address, so its links have to be complete.
        (self.out / "404.html").write_text(re.sub(r'(href|src)="(?:\./)?(?!http|#|")', rf'\1="{ADDRESS}', missing), "utf-8")
        for name in ("style.css", "icon.svg"):
            self.asset(f"site/{name}")
        self.asset("crates/desk-render/fonts/SourceSerif4-Semibold.otf")
        (self.out / "files").mkdir(exist_ok=True)
        for name, source in self.files.items():
            shutil.copyfile(ROOT / source, self.out / "files" / name)
        (self.out / ".nojekyll").touch()
        addresses = "\n".join(f"  <url><loc>{ADDRESS}{a + '/' if a else ''}</loc></url>" for a in results)
        (self.out / "sitemap.xml").write_text(
            f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{addresses}\n</urlset>\n', "utf-8"
        )
        print(f"{len(results)} pages in {self.out}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 site/build.py <folder>")
    Writer(collect(), Path(sys.argv[1])).write()
