"""The tests talk to a running service, exactly as the application does.

By default that is the source tree. With AILSA_DESK_CHEM_RUNTIME set to a directory made by
tools/python-runtime/build.py, the same tests run against the finished runtime.
"""

from __future__ import annotations

import json
import os
import queue
import subprocess
import sys
import threading
from pathlib import Path
from typing import ClassVar

import pytest

DATA = Path(__file__).parent / "data"
PROJECT = Path(__file__).resolve().parents[1]
TIMEOUT = 120


def runtime_directory() -> Path | None:
    value = os.environ.get("AILSA_DESK_CHEM_RUNTIME")
    return Path(value).resolve() if value else None


def service_command(runtime: Path | None) -> tuple[list[str], Path]:
    if runtime is None:
        return [sys.executable, "-B", "-X", "utf8", "-m", "ailsa_desk_chem"], PROJECT
    manifest = json.loads((runtime / "runtime.json").read_text(encoding="utf-8"))
    return [str(runtime / manifest["executable"]), *manifest["arguments"]], runtime


class ServiceError(Exception):
    def __init__(self, error: dict):
        super().__init__(error["message"])
        self.code = error["code"]
        self.kind = error["data"]["kind"]
        self.where = error["data"].get("where")


class Service:
    running: ClassVar[list[Service]] = []

    def __init__(self, runtime: Path | None = None, command: list[str] | None = None, **options):
        default, directory = service_command(runtime)
        options.setdefault("cwd", directory)
        self.process = subprocess.Popen(
            command or default,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            **options,
        )
        self.lines: list[bytes] = []
        self.notifications: list[dict] = []
        self.errors: list[bytes] = []
        self._messages: queue.Queue[dict | None] = queue.Queue()
        self._last_id = 0
        self._readers = [threading.Thread(target=f, daemon=True) for f in (self._read, self._drain)]
        self.running.append(self)
        for reader in self._readers:
            reader.start()

    def _read(self) -> None:
        for line in self.process.stdout:
            self.lines.append(line)
            self._messages.put(json.loads(line))
        self._messages.put(None)

    def _drain(self) -> None:
        self.errors.extend(self.process.stderr)

    def write(self, data: bytes) -> None:
        self.process.stdin.write(data)
        self.process.stdin.flush()

    def send(self, message: dict) -> None:
        self.write(json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False).encode() + b"\n")

    def request(self, method: str, **params) -> int:
        self._last_id += 1
        self.send({"id": self._last_id, "method": method, "params": params})
        return self._last_id

    def next(self) -> dict:
        message = self._messages.get(timeout=TIMEOUT)
        assert message is not None, b"".join(self.errors).decode()
        return message

    def reply(self, request_id) -> dict:
        while True:
            message = self.next()
            if "method" in message:
                self.notifications.append(message)
            else:
                assert message["id"] == request_id
                return message

    def call(self, method: str, **params) -> dict:
        message = self.reply(self.request(method, **params))
        if "error" in message:
            raise ServiceError(message["error"])
        return message["result"]

    def close(self) -> int:
        """End of input; returns the exit code after all output has been read."""
        self.process.stdin.close()
        code = self.process.wait(TIMEOUT)
        for reader in self._readers:
            reader.join(TIMEOUT)
        self.running.remove(self)
        return code


_shared: dict[str, Service] = {}


@pytest.fixture(scope="session")
def service():
    shared = _shared["service"] = Service(runtime_directory())
    yield shared
    assert shared.close() == 0


@pytest.fixture
def fresh_service():
    return Service(runtime_directory())


@pytest.fixture(autouse=True)
def _no_process_is_left_behind():
    before = list(Service.running)
    yield
    for started in [s for s in Service.running if s not in before]:
        # The shared service starts during the first test that uses it and must survive.
        if started is not _shared.get("service"):
            started.process.kill()
            Service.running.remove(started)
