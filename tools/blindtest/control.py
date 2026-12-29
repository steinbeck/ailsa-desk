#!/usr/bin/env python3
"""The control of the blind test: what does the model know without spectra and without the app?

    python3 tools/blindtest/control.py --runs <folder written by run.py> --cases A01,A02 --out <folder>

One question per case with nothing but the molecular formula and the lists of 13C and 1H shifts, as they stand in the atom list at the end of the run; no
numbers of hydrogens, no correlations, no solvent. The model has no tools. It answers with up to five structures. Writes `answers.json` in the form
the grading script reads, and every question with its answer. Nothing in here knows a right answer.
"""

import argparse
import json
import pathlib
import re
import subprocess

ROLE = "You are an expert in the structure elucidation of organic compounds from NMR data."
QUESTION = """Molecular formula: {formula}
13C shifts in ppm: {carbon}
1H shifts in ppm: {proton}

Which constitution is it? Give up to five candidates as SMILES, the most probable first, one per line, each line beginning with its number, such as
"1. CCO". Then say in one sentence whether you recognised the compound or worked it out."""


def atoms(events):
    """The atoms at the end of a run, put together from its changes."""
    found = {}
    for line in events.open(encoding="utf-8"):
        message = json.loads(line)
        if message["event"] != "committed":
            continue
        for change in message["entry"]["changes"]:
            after = change.get("after")
            if after and after["type"] == "atom":
                found[change["id"]] = after
            elif not after:
                found.pop(change["id"], None)
    return list(found.values())


def formula(events):
    for line in events.open(encoding="utf-8"):
        message = json.loads(line)
        if message["event"] == "committed":
            for change in message["entry"]["changes"]:
                after = change.get("after")
                if after and after["type"] == "sample" and after["formula"]:
                    return after["formula"]
    raise ValueError("no formula")


def ask(question, model, effort):
    command = ["claude", "-p", question, "--model", model, "--effort", effort, "--system-prompt", ROLE, "--tools", ""]
    command += ["--strict-mcp-config", "--no-session-persistence", "--setting-sources", "", "--output-format", "json"]
    done = subprocess.run(command, capture_output=True, text=True, check=True, cwd="/", stdin=subprocess.DEVNULL)
    return json.loads(done.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--runs", type=pathlib.Path, required=True)
    parser.add_argument("--cases", required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--model", default="claude-opus-5-6")
    parser.add_argument("--effort", default="high")
    given = parser.parse_args()
    given.out.mkdir(parents=True)
    answers = {}
    for case in given.cases.split(","):
        events = given.runs / case / "events.jsonl"
        listed = atoms(events)
        carbon = sorted((a["shift"] for a in listed if a["element"] == "C" and a["shift"] is not None), reverse=True)
        proton = sorted({round(s, 2) for a in listed for s in a["proton_shifts"]}, reverse=True)
        question = QUESTION.format(
            formula=formula(events),
            carbon=", ".join(f"{s:.1f}" for s in carbon),
            proton=", ".join(f"{s:.2f}" for s in proton),
        )
        reply = ask(question, given.model, given.effort)
        text = reply["result"]
        ranking = [m.strip("`* ") for m in re.findall(r"^\W*\d\W+(\S+)", text, re.MULTILINE)][:5]
        answers[case] = {"ranking": ranking, "status": "control"}
        kept = {"question": question, "answer": text, "models": list(reply.get("modelUsage", {})), "usage": reply.get("usage")}
        (given.out / f"{case}.json").write_text(json.dumps(kept, indent=1, ensure_ascii=False))
        print(f"{case}: {len(ranking)} structures", flush=True)
    (given.out / "answers.json").write_text(json.dumps(answers, indent=1) + "\n")


if __name__ == "__main__":
    main()
