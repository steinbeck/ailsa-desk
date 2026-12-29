"""Lets the core propose atoms and links for a set of cases, without looking at any answer.

    python run.py <core binary> <folder with cases> <output folder> [case ...] [--jobs 6] [--accept] [--seconds 60]

A case is a folder with the measurement and `info.json` (`formula`, `solvent`). For each one the core imports the folder, gets the
formula, proposes atoms and links from every HMBC and COSY and runs the search that follows. Everything it then knows is written to
`<output>/<case>.json` for `judge.py`. `--accept` also accepts the proposal about signals that do not belong to the substance, as a
person would do with one click.

The engine and the chemistry service are found by the environment variables AILSA_DESK_LSD and AILSA_DESK_CHEM_RUNTIME.
"""

import argparse
import json
import os
import struct
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


class Core:
    def __init__(self, binary, data):
        os.makedirs(data, exist_ok=True)
        env = dict(os.environ, AILSA_DESK_DATA=str(data))
        self.process = subprocess.Popen(
            [binary, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env)
        self.number = 0

    def call(self, method, params=None):
        self.number += 1
        body = b"\0" + json.dumps(dict(id=self.number, method=method, params=params)).encode()
        self.process.stdin.write(struct.pack("<I", len(body)) + body)
        self.process.stdin.flush()
        while True:
            head = self.process.stdout.read(4)
            if len(head) < 4:
                raise RuntimeError(f"the core ended during {method}")
            frame = self.process.stdout.read(struct.unpack("<I", head)[0])
            # kind 0 is a message, otherwise a message with raw numbers behind it
            text = frame[1:] if frame[0] == 0 else frame[5 : 5 + struct.unpack("<I", frame[1:5])[0]]
            message = json.loads(text)
            if message.get("id") == self.number:
                return message

    def run(self, command, **arguments):
        return self.call("run", {"command": {"cmd": command, "args": arguments}})

    def entities(self, kind):
        return [e for e in self.call("snapshot")["result"]["entities"] if e["type"] == kind]

    def end(self):
        self.process.stdin.close()
        try:
            self.process.wait(20)
        except subprocess.TimeoutExpired:
            self.process.kill()


def english(message):
    """Text of an answer or of a refusal."""
    part = message.get("error") or message.get("result") or {}
    return (part.get("text") or {}).get("en", "")


def work(binary, folder, data, accept, seconds, combinations, name_solvent=True):
    info = json.load(open(folder / "info.json"))
    out = dict(case=folder.name, formula=info["formula"], solvent=info.get("solvent"), steps=[], began=time.time())
    core = Core(binary, data)
    try:
        core.call("hello")
        core.call("project.new")
        # the quick search behind every change has narrow limits of its own; here the real one is asked
        core.call("settings.set", {"live": {"on": False}})

        def step(command, **arguments):
            answer = core.run(command, **arguments)
            out["steps"].append(dict(command=command, refused="error" in answer, text=english(answer)))
            return "error" not in answer

        step("data.import", paths=[str(folder)])
        sample = dict(formula=info["formula"])
        if info.get("solvent") and name_solvent:
            sample["solvent"] = info["solvent"]
        step("sample.set", **sample)
        settings = dict(time_limit_s=seconds, max_solutions=20000)
        if combinations:
            settings["max_combinations"] = combinations
        if not step("search.set", **settings):
            raise RuntimeError(out["steps"][-1]["text"])
        done = step("atoms.propose")
        if accept:
            answer = core.call("signals.outside")
            out["outside"] = answer.get("result")
            if answer.get("result"):
                step("peaks.set_role", peaks=answer["result"]["peaks"], role="impurity")
                done = step("atoms.propose")
        if done:
            for spectrum in core.entities("spectrum"):
                if spectrum["kind"] in ("cosy", "hmbc"):
                    step("links.propose", spectrum=spectrum["id"], tolerance_indirect=0, tolerance_proton=0)
            answer = core.run("search.start")
            out["steps"].append(dict(command="search.start", refused="error" in answer, text=english(answer)))
            limit, run = time.time() + 10 * seconds, None
            while "error" not in answer and time.time() < limit:
                time.sleep(0.3)
                run = core.entities("run")[-1]
                if run["state"] == "done":
                    break
            if run:
                out["search"] = {k: run[k] for k in ("outcome", "structures", "solutions", "seconds", "combinations_skipped")}
                out["search"]["combinations"] = len(run["combinations"])
                if run["structures"]:
                    answer = core.call("candidates", {"run": run["id"], "most": 200})
                    out["candidates"] = answer.get("result") or english(answer)
        out["insight"] = core.call("atoms.insight").get("result")
        for kind in ("spectrum", "peak", "range", "atom", "link"):
            out[kind] = core.entities(kind)
    except Exception as e:  # one case must not end the whole run
        out["failed"] = f"{type(e).__name__}: {e}"
    finally:
        core.end()
    out["seconds"] = round(time.time() - out.pop("began"), 1)
    return out


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary")
    p.add_argument("cases", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("only", nargs="*")
    p.add_argument("--jobs", type=int, default=6)
    p.add_argument("--accept", action="store_true")
    p.add_argument("--no-solvent", action="store_true", help="leave the solvent to the files and the lines of the 13C spectrum")
    p.add_argument("--seconds", type=int, default=60)
    p.add_argument("--combinations", type=int, help="most combinations of open alternatives; without it the default of the app")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    cases = sorted(f for f in a.cases.iterdir() if (f / "info.json").exists() and (not a.only or f.name in a.only))

    def one(folder):
        result = work(a.binary, folder, a.out / "data" / folder.name, a.accept, a.seconds, a.combinations, not a.no_solvent)
        json.dump(result, open(a.out / f"{folder.name}.json", "w"))
        found = result.get("search") or {}
        print(folder.name, result.get("failed") or found.get("outcome") or result["steps"][-1]["text"][:150], found.get("structures", ""),
              f"{found.get('combinations', 0)} of {found.get('combinations', 0) + found.get('combinations_skipped', 0)} combinations",
              f"{result['seconds']} s", flush=True)

    with ThreadPoolExecutor(a.jobs) as pool:
        list(pool.map(one, cases))


if __name__ == "__main__":
    main()
