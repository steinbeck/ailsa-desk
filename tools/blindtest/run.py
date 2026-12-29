#!/usr/bin/env python3
"""Runs of an AI on cases whose answer nobody tells it; the protocol is docs/BLIND-TEST.md.

    python3 tools/blindtest/run.py --core <ailsa-desk-core> --cases <folder with one folder per case> --out <folder> [--only A01,A02]
        [--commit <what the core was built from>] [--forbid <folder or file> ...] [--minutes 60]

Talks to the same core as the window does, over the same protocol, with the same tools for the AI. A case folder holds the spectra and
`info.json` with `formula` and `solvent`; the name of the folder is not given to the AI. Per case it writes

    events.jsonl      everything that happened, as the core told it
    case.ailsadesk    the project, which the app opens
    transcript.md     the same for people: what was done, why, and what was said
    answer.json       how it ended, the structure proposed, the list behind it, time and usage

and once `log.json` with versions, model, hash of the instructions and limits. A case that has an answer is never run again; a run that broke off
is an answer as well. Nothing in here knows a right answer.
"""

import argparse
import datetime
import json
import os
import pathlib
import struct
import subprocess
import sys
import threading
import time

LIVE = {"running", "paused", "asking", "taken_over"}
REPLY = "I know nothing more about the sample. Decide by the spectra."


class Core:
    """The core as a child process: frames with a length before them, JSON inside."""

    def __init__(self, command, env):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)
        self.number = 0
        self.heard = []
        self.on_event = lambda _: None

    def read(self):
        head = self.process.stdout.read(4)
        if len(head) < 4:
            raise EOFError("the core ended")
        body = self.process.stdout.read(struct.unpack("<I", head)[0])
        if body[0] == 0:
            return json.loads(body[1:])
        length = struct.unpack("<I", body[1:5])[0]
        return json.loads(body[5 : 5 + length])

    def next(self):
        message = self.read()
        if "event" in message:
            self.on_event(message)
        return message

    def ask(self, method, params=None):
        self.number += 1
        number = self.number
        body = b"\0" + json.dumps({"id": number, "method": method, "params": params}).encode()
        self.process.stdin.write(struct.pack("<I", len(body)) + body)
        self.process.stdin.flush()
        while True:
            message = self.next()
            if message.get("id") == number and "event" not in message:
                if "error" in message:
                    raise RuntimeError(f"{method}: {message['error']['text']['en']}")
                return message.get("result")

    def run(self, command, **arguments):
        return self.ask("run", {"command": {"cmd": command, "args": arguments}})

    def end(self):
        self.process.stdin.close()
        try:
            self.process.wait(30)
        except subprocess.TimeoutExpired:
            self.process.kill()


def forbidding(folders):
    """A command that keeps the core and all it starts from reading these folders; checked before it is relied upon."""
    if not folders:
        return []
    missing = [f for f in folders if not f.exists()]
    if missing:
        sys.exit("a folder that is to be shut off does not exist; is its name right?")
    if sys.platform != "darwin":
        sys.exit("--forbid needs the sandbox of macOS; elsewhere use an account of its own")
    paths = "".join(f' (subpath "{pathlib.Path(f).resolve()}")' for f in folders)
    command = ["/usr/bin/sandbox-exec", "-p", f"(version 1)(allow default)(deny file-read* file-write*{paths})"]
    for folder in folders:
        look = ["/bin/ls", folder] if folder.is_dir() else ["/bin/cat", folder]
        if subprocess.run([*command, *look], capture_output=True, check=False).returncode == 0:
            sys.exit("a folder that must not be read can be read")
    return command


class Transcript:
    def __init__(self, path):
        self.file = path.open("w", encoding="utf-8")
        self.words = ""
        self.began = time.monotonic()

    def line(self, text):
        self.say_words()
        minutes, seconds = divmod(int(time.monotonic() - self.began), 60)
        self.file.write(f"`{minutes:02}:{seconds:02}` {text}\n\n")
        self.file.flush()

    def say_words(self):
        words, self.words = self.words.strip(), ""
        if words:
            self.file.write("".join(f"> {line}\n" for line in words.split("\n")) + "\n")

    def hear(self, message):
        if message["event"] == "ai":
            news = message["news"]
            if news["is"] == "text":
                self.words += news["more"]
            elif news["is"] == "call":
                self.line(f"looks: {news['tool']} `{json.dumps(news['input'], ensure_ascii=False)[:300]}`")
        elif message["event"] == "committed":
            entry = message["entry"]
            why = f" — {entry['why']}" if entry.get("why") else ""
            self.line(f"**{entry['actor']['who']}**: {entry['text']['en']}{why}")


def concluded(entities):
    """What is claimed at the end, and the order it was taken from: that of the search the conclusion names, which need not be the last."""
    # What the program calls an outcome is the conclusion people see.
    stated = [e for e in entities if e["type"] == "outcome" and not e.get("withdrawn")]
    orders = {e["id"]: e for e in entities if e["type"] == "ranking"}
    order = orders.get(stated[-1]["ranking"]) if stated else None
    if order is None and orders:
        order = list(orders.values())[-1]
    result = {"list": [c["smiles"] for c in order["best"]] if order else [], "of": order["total"] if order else 0}
    if stated:
        result.update(conclusion=stated[-1]["kind"], proposed=stated[-1]["smiles"])
    return result


def play(core_command, env, case, out, minutes):
    """One run. Returns what is written into answer.json."""
    info = json.loads((case / "info.json").read_text())
    out.mkdir(parents=True)
    env = {**env, "AILSA_DESK_DATA": str(out / "data")}
    (out / "data").mkdir()
    events = (out / "events.jsonl").open("w", encoding="utf-8")
    transcript = Transcript(out / "transcript.md")
    run = {}

    def hear(message):
        if message["event"] in ("ai", "committed"):
            events.write(json.dumps(message, ensure_ascii=False) + "\n")
            events.flush()
            transcript.hear(message)
        if message["event"] == "committed":
            for change in message["entry"]["changes"]:
                after = change.get("after")
                if after and after["type"] == "ai_run":
                    run.update(after)

    core = Core(core_command, env)
    core.on_event = hear
    answer = {"ended": "failed", "minutes": None, "proposed": None, "list": []}
    began = time.monotonic()
    # The core is asked nothing while it works, so somebody else has to look at the clock.
    clock = threading.Timer(minutes * 60, core.process.terminate)
    try:
        core.ask("hello")
        core.ask("project.new")
        core.run("data.import", paths=[str(case)])
        core.run("sample.set", formula=info["formula"], solvent=info["solvent"])
        core.ask("project.save_as", {"path": str(out / "case.ailsadesk"), "replace": True})
        needs = core.ask("ai.needs", {"service": "claude_code"})
        core.run("consent.give", recipient=needs["recipient"], address=needs["address"], kinds=needs["kinds"])
        began = time.monotonic()
        clock.start()
        core.ask("ai.start", {"service": "claude_code", "language": "en"})
        asked = None
        while not run or run["state"]["state"] in LIVE:
            core.next()
            state = run.get("state", {})
            if state.get("state") == "asking" and state != asked:
                asked = state
                if state.get("wants"):
                    core.ask("ai.decide", {"agree": True})
                else:
                    core.ask("ai.say", {"text": REPLY})
            elif state.get("state") != "asking":
                asked = None
        answer["minutes"] = round((time.monotonic() - began) / 60, 1)
        clock.cancel()
        answer["ended"] = run["state"]["state"]
        answer.update(concluded(core.ask("snapshot")["entities"]))
        core.ask("project.close")
    except (EOFError, OSError, RuntimeError) as error:
        answer["minutes"] = round((time.monotonic() - began) / 60, 1)
        answer["ended"] = "time" if answer["minutes"] >= minutes else "failed"
        answer["why"] = str(error)
    finally:
        clock.cancel()
        core.end()
        transcript.say_words()
    answer["usage"] = run.get("usage")
    answer["model"] = run.get("model")
    answer["instructions"] = run.get("strategy")
    return answer


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--core", type=pathlib.Path, required=True)
    parser.add_argument("--cases", type=pathlib.Path, required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--only", default="")
    parser.add_argument("--commit", default="unknown")
    parser.add_argument("--forbid", type=pathlib.Path, action="append", default=[])
    parser.add_argument("--minutes", type=float, default=60)
    given = parser.parse_args()
    given.core, given.cases, given.out = (p.resolve() for p in (given.core, given.cases, given.out))
    wanted = set(filter(None, given.only.split(",")))
    cases = [c for c in sorted(given.cases.iterdir()) if (c / "info.json").exists() and (not wanted or c.name in wanted)]
    if wanted - {c.name for c in cases}:
        sys.exit(f"no such case: {', '.join(sorted(wanted - {c.name for c in cases}))}")
    given.out.mkdir(parents=True, exist_ok=True)
    log = given.out / "log.json"
    lines = json.loads(log.read_text()) if log.exists() else []
    version = subprocess.run([given.core, "--version"], capture_output=True, text=True, check=False).stdout.strip()
    claude = subprocess.run(["claude", "--version"], capture_output=True, text=True, check=False).stdout.strip()
    for case in cases:
        out = given.out / case.name
        if out.exists():
            print(f"{case.name}: has been run, left alone")
            continue
        # Neither the other cases nor what came out of them can be read during this run.
        others = [c for c in given.cases.iterdir() if c.is_dir() and c != case] + [o for o in given.out.iterdir() if o.is_dir()]
        shut = [*given.forbid, *others]
        command = [*forbidding(shut), str(given.core), "serve"]
        start = datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds")
        lines.append(
            {
                "case": case.name,
                "start": start,
                "program": version,
                "commit": given.commit,
                "claude_code": claude,
                "limit_minutes": given.minutes,
                "folders_forbidden": len(shut),
            }
        )
        log.write_text(json.dumps(lines, indent=1))
        answer = play(command, dict(os.environ), case, out, given.minutes)
        (out / "answer.json").write_text(json.dumps(answer, indent=1))
        lines[-1].update(model=answer["model"], instructions=answer["instructions"], ended=answer["ended"])
        log.write_text(json.dumps(lines, indent=1))
        usage = answer["usage"] or {}
        print(f"{case.name}: {answer['ended']}, {answer.get('conclusion')}, {answer['minutes']} min, {usage.get('requests')} requests", flush=True)


if __name__ == "__main__":
    main()
