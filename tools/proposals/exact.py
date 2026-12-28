"""Asks the core whether the known structure satisfies every proposed entry, with its exact check.

    python exact.py <core binary> <folder with cases> <keys.json> <output.json> [--jobs 6]

`judge.py` finds an assignment by itself and can be too kind, for instance with equivalent atoms. This proposes atoms and links anew in the
same way as `run.py` and hands the structure to the method `idea`. Writes verdict and least number of violated entries per case;
`judge.py --exact <output.json>` then uses these verdicts.
"""

import argparse
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from run import Core, english


def ask(binary, folder, data, smiles):
    info = json.load(open(folder / "info.json"))
    core = Core(binary, data)
    try:
        core.call("hello")
        core.call("project.new")
        core.call("settings.set", {"live": {"on": False}})
        core.run("data.import", paths=[str(folder)])
        core.run("sample.set", formula=info["formula"], **({"solvent": info["solvent"]} if info.get("solvent") else {}))
        core.run("atoms.propose")
        for spectrum in core.entities("spectrum"):
            if spectrum["kind"] in ("cosy", "hmbc"):
                core.run("links.propose", spectrum=spectrum["id"], tolerance_indirect=0, tolerance_proton=0)
        answer = core.call("idea", {"text": smiles})
        idea = answer.get("result")
        if idea is None:
            return dict(verdict="not checked", why=english(answer))
        return dict(verdict=idea["verdict"], at_least=idea.get("at_least"), complete=idea.get("complete"), against=idea.get("against"))
    except Exception as e:  # one case must not end the whole run
        return dict(verdict="failed", why=f"{type(e).__name__}: {e}")
    finally:
        core.end()


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary")
    p.add_argument("cases", type=Path)
    p.add_argument("keys", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--jobs", type=int, default=6)
    a = p.parse_args()
    keys = json.load(open(a.keys))
    cases = sorted(f for f in a.cases.iterdir() if (f / "info.json").exists() and f.name in keys)
    data = a.out.with_suffix("")
    with ThreadPoolExecutor(a.jobs) as pool:
        found = list(pool.map(lambda f: ask(a.binary, f, data / f.name, keys[f.name]["smiles"]), cases))
    a.out.write_text(json.dumps({f.name: r for f, r in zip(cases, found)}, indent=1))


if __name__ == "__main__":
    main()
