"""Measure start-up, speed and memory of a finished runtime.

    uv run --project python --group measure python tools/python-runtime/measure.py dist/ailsa-desk-chem-….tar.gz

"First start" is the first start after unpacking, with emptied file caches where the system allows it
without a password. The other values are medians of repeated starts.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import statistics
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
from pathlib import Path

import psutil

REFERENCE = Path(__file__).resolve().parents[2] / "python" / "tests" / "data" / "reference.json"
PING_EVERY = 0.02


class Start:
    """One run of the service: pings from the first moment on, and a prediction that waits for the libraries."""

    def __init__(self, runtime: Path):
        manifest = json.loads((runtime / "runtime.json").read_text(encoding="utf-8"))
        self._arrived = {}
        self._condition = threading.Condition()
        self._begin = time.perf_counter()
        command = [str(runtime / manifest["executable"]), *manifest["arguments"]]
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        threading.Thread(target=self._read, daemon=True).start()
        sent = {}
        self.send("prediction", "predict.c13", mols=[{"smiles": "CC(C)Cc1ccc(cc1)C(C)C(=O)O"}])
        while "prediction" not in self._arrived:
            name = f"ping {len(sent)}"
            sent[name] = time.perf_counter() - self._begin
            self.send(name, "ping")
            time.sleep(PING_EVERY)
        self.wait(name)
        self.first_ping = self._arrived["ping 0"][0]
        self.slowest_ping = max(self._arrived[n][0] - t for n, t in list(sent.items())[1:])
        self.ready = self._arrived["$/ready"][0]
        self.first_prediction = self._arrived["prediction"][0]

    def _read(self) -> None:
        for line in self.process.stdout:
            now = time.perf_counter() - self._begin
            message = json.loads(line)
            with self._condition:
                self._arrived.setdefault(message.get("id") or message["method"], (now, message))
                self._condition.notify_all()

    def send(self, name: str, method: str, **params) -> None:
        message = {"jsonrpc": "2.0", "id": name, "method": method, "params": params}
        self.process.stdin.write(json.dumps(message).encode() + b"\n")
        self.process.stdin.flush()

    def wait(self, name: str) -> dict:
        with self._condition:
            if not self._condition.wait_for(lambda: name in self._arrived, timeout=300):
                sys.exit(f"no reply to {name}")
            return self._arrived[name][1]["result"]

    def timed(self, name: str, method: str, **params) -> float:
        start = time.perf_counter()
        self.send(name, method, **params)
        self.wait(name)
        return time.perf_counter() - start

    def close(self) -> None:
        self.process.stdin.close()
        self.process.wait(60)


def empty_file_caches() -> bool:
    commands = {
        "Darwin": ["sudo", "-n", "purge"],
        "Linux": ["sudo", "-n", "sh", "-c", "sync; echo 3 > /proc/sys/vm/drop_caches"],
    }
    command = commands.get(platform.system())
    try:
        return (
            command is not None and subprocess.run(command, capture_output=True, timeout=120).returncode == 0
        )
    except subprocess.TimeoutExpired:
        return False


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("archive", type=Path)
    parser.add_argument("--repeat", type=int, default=7)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as scratch:
        with tarfile.open(args.archive) as tar:
            tar.extractall(scratch, filter="data")
        (runtime,) = Path(scratch).iterdir()
        emptied = empty_file_caches()
        first = Start(runtime)
        first.close()
        warm = [Start(runtime) for _ in range(args.repeat - 1)]
        for start in warm:
            start.close()
        service = Start(runtime)
        idle = psutil.Process(service.process.pid).memory_info().rss
        structures = [{"smiles": x["smiles"]} for x in json.loads(REFERENCE.read_text(encoding="utf-8"))]
        carbons = [s for s in structures if s["smiles"].count("C") + s["smiles"].count("c") >= 8]
        single = statistics.median(
            service.timed(f"single {i}", "predict.c13", mols=[s]) for i, s in enumerate(carbons * 3)
        )
        batch = carbons * 20
        batched = service.timed("batch", "predict.c13", mols=batch) / len(batch)
        busy = psutil.Process(service.process.pid).memory_info().rss
        service.close()

    def median(attribute: str) -> float:
        return statistics.median(getattr(s, attribute) for s in warm)

    processor = platform.processor() or platform.machine()
    lines = [
        f"### Measurements on {platform.system()} {platform.release()}, {processor}, {os.cpu_count()} threads",
        "",
        f"First start after unpacking, file caches {'emptied' if emptied else 'not emptied'}.",
        "",
        "| | first start | later starts (median) |",
        "|---|---|---|",
        *(
            f"| {label} | {getattr(first, attribute) * 1e3:.0f} ms | {median(attribute) * 1e3:.0f} ms |"
            for label, attribute in (
                ("first `ping` answered", "first_ping"),
                ("slowest later `ping` while loading", "slowest_ping"),
                ("libraries and models loaded", "ready"),
                ("first prediction answered", "first_prediction"),
            )
        ),
        "",
        "| | |",
        "|---|---|",
        f"| prediction, one structure per call | {single * 1e3:.1f} ms |",
        f"| prediction, {len(batch)} structures in one call | {batched * 1e3:.2f} ms per structure |",
        f"| memory after start / after the batch | {idle / 1e6:.0f} MB / {busy / 1e6:.0f} MB |",
        "",
    ]
    print("\n".join(lines))
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
