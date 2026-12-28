#!/usr/bin/env python3
"""Gets the real reference database with the app's core, kills it in between, searches, and deletes everything again.

  real_download.py <ailsa-desk-core> <empty folder> [thrifty]

Moves 1.2 GB and needs 6 GB on the disk; not for CI. `thrifty` deletes the archive while it is unpacked (needs a debug
build, which accepts another offer).
"""

import json
import os
import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path


class Core:
    def __init__(self, program: str, folder: str) -> None:
        self.begun = time.monotonic()
        self.process = subprocess.Popen(
            [program, "serve", "--data", folder], stdin=subprocess.PIPE, stdout=subprocess.PIPE
        )
        self.number = 0

    def ask(self, method: str, params: object = None) -> object:
        self.number += 1
        body = b"\0" + json.dumps({"id": self.number, "method": method, "params": params}).encode()
        self.process.stdin.write(struct.pack("<I", len(body)) + body)
        self.process.stdin.flush()
        while True:
            message = self.next()
            if message.get("id") == self.number:
                if "error" in message:
                    raise SystemExit(f"{method}: {message['error']}")
                return message["result"]

    def next(self) -> dict:
        (length,) = struct.unpack("<I", self.process.stdout.read(4))
        return json.loads(self.process.stdout.read(length)[1:])

    def follow(self, until) -> dict:
        """Reads news of the database until one of them satisfies the condition."""
        work = None
        while True:
            message = self.next()
            if message.get("event") != "lookup":
                continue
            stage = message["status"]["stage"]
            if stage.get("work") != work:
                work = stage.get("work")
                speed = f", {stage['speed'] / 1e6:.0f} MB/s" if stage.get("speed") else ""
                print(f"  {time.monotonic() - self.begun:6.1f} s  {work or stage['is']}{speed}", flush=True)
            if until(message["status"]):
                return message["status"]

    def kill(self) -> None:
        self.process.kill()
        self.process.wait()


def parts(folder: Path) -> str:
    files = sorted((folder / "reference").rglob("*"))
    return f"{sum(f.stat().st_size for f in files if f.is_file()) / 1e9:.2f} GB in {len(files)} files"


def main() -> None:
    program, folder = sys.argv[1], Path(sys.argv[2])
    if "thrifty" in sys.argv[3:]:
        offer = {
            "url": "https://ndownloader.figshare.com/files/72320854",
            "what": {
                "name": "AILSA reference database, version 6",
                "size": 1159084658,
                "md5": "d13ad76a9012df8f0a66ad81e804bac9",
            },
            "doi": "10.6084/m9.figshare.31073554",
            "host": "figshare.com",
            "unpacked": 4591173632,
            "list": 117500000,
            "piece": 64 << 20,
            "reserve": 200000000,
            "thrifty": True,
        }
        path = folder.with_suffix(".offer.json")
        path.write_text(json.dumps(offer))
        os.environ["AILSA_DESK_LOOKUP_OFFER"] = str(path)
    working = lambda work, share: lambda s: (  # noqa: E731
        s["stage"].get("work") == work and s["stage"]["done"] > share * s["stage"]["total"]
    )
    for stop in [working("downloading", 0.3), working("downloading", 0.7), working("unpacking", 0.4)]:
        core = Core(program, str(folder))
        print("start:", core.ask("lookup.status")["stage"], flush=True)
        core.ask("lookup.download", {"agreed": True})
        core.follow(stop)
        core.kill()
        print("killed:", parts(folder), flush=True)
    core = Core(program, str(folder))
    print("start:", core.ask("lookup.status")["stage"], flush=True)
    core.ask("lookup.download", {"agreed": True})
    print("end:", core.follow(lambda s: s["stage"]["is"] != "working"), flush=True)
    print(parts(folder))
    # Camphor (C10H16O), shifts as in textbooks.
    signals = [{"shift": s, "hydrogens": None} for s in (219.7, 57.8, 46.8, 43.3, 43.1, 29.9, 27.1, 19.8, 19.2, 9.3)]
    for formula in ("C10H16O", None):
        answer = core.ask("lookup.search", {"signals": signals, "formula": formula, "tolerance": None, "most": 5})
        print(f"{formula}: {answer['found']['compared']} compounds in {answer['seconds']:.3f} s", end=": ")
        print(", ".join(f"{h['name'][:40]} {h['score']:.2f}" for h in answer["found"]["hits"]))
    print("removed:", core.ask("lookup.remove")["stage"], "left:", list(folder.glob("reference*")))
    core.kill()
    shutil.rmtree(folder)


if __name__ == "__main__":
    main()
