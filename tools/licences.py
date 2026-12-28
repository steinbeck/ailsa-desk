#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Collects name, version, licence and licence text of everything that is part of the packaged app.

    python3 tools/licences.py --out licences.json [--chem FOLDER] [--engines FOLDER] [--shell NAME VERSION LICENCE FILE]

Sources: `cargo metadata` for the Rust crates linked into the core on the three systems, `ui/package-lock.json` for the
packages of the interface, `runtime.json` of the chemistry runtime, `third_party/engines.lock.json` for the engines, and the list
TAKEN_OVER below for fonts and ported code. The app
shows the result under "About"; the packaging step writes it beside the other resources. A component without a licence text
is an error, not a gap to be found later.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ["aarch64-apple-darwin", "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
TEXT_NAMES = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.I)

# C code that crates bring along and that Cargo does not know about.
INSIDE = {
    "libsqlite3-sys": ("SQLite", "https://sqlite.org", "blessing", "SQLite is in the public domain: https://sqlite.org/copyright.html"),
    "zstd-sys": ("Zstandard", "https://github.com/facebook/zstd", "BSD-3-Clause", "zstd/LICENSE"),
}

# What we took over ourselves and no package manager knows: fonts, code ported from others, code written after a reference
# implementation. NOTICE says where it is used; whatever stands here has to be named there. Each entry: part, name, version,
# licence, address, whose it is, and the text of the licence: a file, a section of NOTICE, or nothing for the MIT licence.
OFL = "crates/desk-render/fonts/OFL.txt"
TAKEN_OVER = [
    ("fonts", "Source Sans 3", "3.052", "OFL-1.1", "https://github.com/adobe-fonts/source-sans", None, OFL),
    ("fonts", "Source Serif 4", "4.005", "OFL-1.1", "https://github.com/adobe-fonts/source-serif", None, OFL),
    ("core", "nmrglue (ported code)", "0.12", "BSD-3-Clause", "https://www.nmrglue.com", None, "NOTICE: Licence text of nmrglue"),
    ("core", "MS-Numpress (ported code)", None, "Apache-2.0", "https://github.com/ms-numpress/ms-numpress",
     "Copyright 2013 Johan Teleman. Written anew in Rust after the reference implementation.", "third_party/licences/Apache-2.0.txt"),
    ("core", "AILSA (ported code)", "0.1.0", "MIT", "https://github.com/steinbeck/ailsa", "2026 Christoph Steinbeck", None),
]  # fmt: skip

MIT = """MIT License

Copyright (c) {who}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation
files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy,
modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"""


def notice(number):
    """A section of NOTICE, without its heading."""
    parts = re.split(r"^\d+\. .*\n-+\n", (ROOT / "NOTICE").read_text("utf-8"), flags=re.M)
    return parts[number]


def ported(out):
    """Fonts, and code of others that was ported: no package manager knows about either."""
    # Many crates bring this text along.
    apache = [t for t in out.texts if "Apache License" in t[:200] and "TERMS AND CONDITIONS" in t][:1]
    out.add("core", "Source Sans 3 and Source Serif 4", None, "OFL-1.1", "https://github.com/adobe-fonts", [(ROOT / "crates/desk-render/fonts/OFL.txt").read_text("utf-8")])
    out.add("core", "nmrglue (ported in part)", "0.12", "BSD-3-Clause", "https://www.nmrglue.com", [notice(6)])
    out.add("core", "MS-Numpress (ported in part)", None, "Apache-2.0 OR BSD-3-Clause", "https://github.com/ms-numpress/ms-numpress", apache)


class List:
    def __init__(self):
        self.components, self.texts, self.missing = [], [], []

    def add(self, part, name, version, licence, home, texts):
        texts = [t.strip().replace("\r\n", "\n") for t in texts if t.strip()]
        if not licence or not texts:
            self.missing.append(f"{name} {version}: licence {licence or 'unknown'}, {len(texts)} texts")
        numbers = []
        for text in texts:
            if text not in self.texts:
                self.texts.append(text)
            numbers.append(self.texts.index(text))
        self.components.append({"part": part, "name": name, "version": version or None, "licence": licence, "home": home or None, "texts": numbers})


def texts_in(folder):
    files = sorted(p for p in folder.iterdir() if p.is_file() and TEXT_NAMES.match(p.name) and p.suffix not in (".rs", ".html"))
    return [p.read_text("utf-8", "replace") for p in files]


def crates(out):
    """Everything linked into the core: normal dependencies, not those of tests or build scripts."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    for target in TARGETS:
        command += ["--filter-platform", target]
    data = json.loads(subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    own = set(data["workspace_members"])
    macros = lambda p: any("proc-macro" in t["kind"] for t in p["targets"])
    todo = [i for i in own if packages[i]["name"] == "desk-app"]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for dep in nodes[i]["deps"]:
            # Procedural macros run in the compiler; nothing of them ends up in the program.
            if any(k["kind"] is None for k in dep["dep_kinds"]) and not macros(packages[dep["pkg"]]):
                todo.append(dep["pkg"])
    for p in sorted((packages[i] for i in seen - own), key=lambda p: p["name"]):
        folder = Path(p["manifest_path"]).parent
        texts = texts_in(folder)
        licence = (p["license"] or "").replace("/", " OR ")
        if not texts and "MIT" in licence:
            texts = [MIT.format(who=", ".join(re.sub(r"\s*<.*?>", "", a) for a in p["authors"]) or f"the authors of {p['name']}")]
        out.add("core", p["name"], p["version"], licence, p["repository"] or p["homepage"], texts)
        if p["name"] in INSIDE:
            name, home, licence, text = INSIDE[p["name"]]
            file = folder / text
            out.add("core", name, None, licence, home, [file.read_text("utf-8") if file.is_file() else text])


def section(name):
    """The text below one of the numbered headings of NOTICE."""
    text = (ROOT / "NOTICE").read_text("utf-8")
    found = re.search(rf"^\d+\. {re.escape(name)}\n-+\n(.*?)(?=^\d+\. [^\n]+\n-+\n|\Z)", text, flags=re.M | re.S)
    return found[1] if found else ""


def taken_over(out):
    notice = (ROOT / "NOTICE").read_text("utf-8")
    for part, name, version, licence, home, whose, source in TAKEN_OVER:
        if name.removesuffix(" (ported code)") not in notice:
            out.missing.append(f"{name}: not named in NOTICE")
        if source is None:
            texts = [MIT.format(who=whose)]
        else:
            text = section(source.removeprefix("NOTICE: ")) if source.startswith("NOTICE: ") else (ROOT / source).read_text("utf-8")
            texts = [whose, text] if whose and text else [text]
        out.add(part, name, version, licence, home, texts)


def packages(out):
    folder = ROOT / "ui"
    lock = json.loads((folder / "package-lock.json").read_text("utf-8"))["packages"]
    for path, p in sorted(lock.items()):
        if not path or p.get("dev") or p.get("devOptional") or p.get("link"):
            continue
        place = folder / path
        if not place.is_dir():
            if p.get("optional"):
                continue
            sys.exit(f"{path} is not installed: run `npm ci` in ui/ first")
        about = json.loads((place / "package.json").read_text("utf-8"))
        home = about.get("repository") or about.get("homepage") or ""
        home = home.get("url", "") if isinstance(home, dict) else home
        home = re.sub(r"^git\+|\.git$", "", home)
        texts = texts_in(place)
        licence = p.get("license") or about.get("license")
        if not texts and licence == "MIT":
            who = about.get("author") or f"the authors of {about['name']}"
            texts = [MIT.format(who=who.get("name") if isinstance(who, dict) else re.sub(r"\s*<.*?>", "", who))]
        out.add("interface", about["name"], about["version"], licence, home, texts)


def engines(out, folder):
    lock = json.loads((ROOT / "third_party" / "engines.lock.json").read_text("utf-8"))["sources"]
    texts = {p.name: p.read_text("utf-8", "replace") for p in (folder / "licenses").glob("*.txt")} if folder else {}
    of = {"lsd": ["LSD-GPL-2.0.txt"], "surge": ["surge-COPYRIGHT.txt", "Apache-2.0.txt"], "nauty": ["nauty-COPYRIGHT.txt", "Apache-2.0.txt"]}
    for key, e in lock.items():
        out.add("engines", e["name"], e["version"], e["license"], e["homepage"], [texts[n] for n in of[key] if n in texts])
    for name, text in texts.items():
        if name.startswith("mingw"):
            out.add("engines", "MinGW-w64 runtime", None, "ZPL-2.1 AND others", "https://www.mingw-w64.org", [text])


def chemistry(out, folder):
    about = json.loads((folder / "runtime.json").read_text("utf-8"))
    parts = re.split(r"^={100}\n", (folder / "THIRD-PARTY-LICENSES.txt").read_text("utf-8"), flags=re.M)
    # Heading and text take turns after the title of the file.
    texts = {}
    for head, text in zip(parts[1::2], parts[2::2]):
        texts[head.splitlines()[0].strip()] = text
    for c in about["components"]:
        title = " ".join(filter(None, [c["name"], c.get("version")]))
        found = texts.get(title) or next((t for h, t in texts.items() if h.startswith(c["name"])), "")
        note = [c["note"]] if c.get("note") else []
        out.add("chemistry", c["name"], c.get("version"), c["licence"], c.get("home"), note + [found])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--chem", type=Path, help="folder of the chemistry runtime")
    parser.add_argument("--engines", type=Path, help="unpacked archive of the engines")
    parser.add_argument("--shell", nargs=4, action="append", default=[], metavar=("NAME", "VERSION", "LICENCE", "FILE"))
    arguments = parser.parse_args()
    out = List()
    if arguments.engines:
        engines(out, arguments.engines)
    if arguments.chem:
        chemistry(out, arguments.chem)
    taken_over(out)
    crates(out)
    ported(out)
    packages(out)
    for name, version, licence, file in arguments.shell:
        out.add("shell", name, version, licence, None, [Path(file).read_text("utf-8", "replace")])
    if out.missing:
        sys.exit("No licence text for:\n  " + "\n  ".join(out.missing))
    if arguments.out:
        arguments.out.write_text(json.dumps({"components": out.components, "texts": out.texts}, ensure_ascii=False, indent=1), "utf-8")
    parts = {}
    for c in out.components:
        parts[c["part"]] = parts.get(c["part"], 0) + 1
    print(", ".join(f"{k} {n}" for k, n in parts.items()), f"; {len(out.texts)} texts, {sum(map(len, out.texts)) // 1024} KiB")


if __name__ == "__main__":
    main()
