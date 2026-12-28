"""JSON-RPC 2.0 over stdin and stdout, one message per line.

The main thread only reads: it answers ``ping`` and accepts ``$/cancel`` at any time. A worker thread
first loads the chemistry libraries and then runs the other calls one after another.
"""

from __future__ import annotations

import json
import os
import queue
import sys
import threading
import time
import traceback

from . import PROTOCOL_VERSION, __version__
from .errors import (
    CANCELLED,
    INTERNAL_ERROR,
    INVALID_REQUEST,
    METHOD_NOT_FOUND,
    PARSE_ERROR,
    UNAVAILABLE,
    RpcError,
    invalid_params,
)

METHOD_NAMES = frozenset(
    {
        "mol.from_molblock",
        "mol.from_smiles",
        "mol.layout",
        "mol.to_sdf",
        "mol.substructure",
        "lsd.parse_solutions",
        "predict.c13",
        "rank.candidates",
    }
)
MAX_LINE = 256 * 1024 * 1024
PROGRESS_INTERVAL = 0.1


class Channel:
    """The only writer to the client; whole lines, from any thread."""

    def __init__(self, stream):
        self._stream = stream
        self._lock = threading.Lock()

    def send(self, message: dict) -> None:
        # Pure ASCII with \u escapes is valid UTF-8 and independent of every locale setting.
        line = json.dumps({"jsonrpc": "2.0", **message}, separators=(",", ":"), allow_nan=False)
        data = memoryview(line.encode("ascii") + b"\n")
        try:
            with self._lock:
                while data:
                    data = data[self._stream.write(data) :]
        except OSError:
            # The client is gone, so nobody is left to compute for.
            os._exit(0)


class Call:
    """One queued or running request."""

    def __init__(self, channel: Channel, request_id, method: str, params: dict):
        self._channel = channel
        self.id = request_id
        self.method = method
        self.params = params
        self.cancelled = threading.Event()
        self._last_report = time.monotonic()

    def progress(self, stage: str, done: int, total: int | None) -> None:
        if self.cancelled.is_set():
            raise RpcError(CANCELLED, "the call was cancelled")
        now = time.monotonic()
        if now - self._last_report >= PROGRESS_INTERVAL:
            self._last_report = now
            params = {"id": self.id, "stage": stage, "done": done, "total": total}
            self._channel.send({"method": "$/progress", "params": params})


class Server:
    def __init__(self, channel: Channel):
        self._channel = channel
        self._queue: queue.SimpleQueue[Call | None] = queue.SimpleQueue()
        self._calls: dict[object, Call] = {}
        self._calls_lock = threading.Lock()
        self._state = "loading"
        self._problem: str | None = None

    def run(self, stream) -> None:
        worker = threading.Thread(target=self._work, name="chemistry", daemon=True)
        worker.start()
        while line := stream.readline(MAX_LINE + 1):
            if len(line) > MAX_LINE:
                while line and not line.endswith(b"\n"):
                    line = stream.readline(MAX_LINE)
                self._reply_error(None, RpcError(INVALID_REQUEST, "the message is too long"))
            elif line.strip():
                self._receive(line)
        # End of input: finish what was asked for, then leave.
        if self._calls:
            self._queue.put(None)
            worker.join()

    # ------------------------------------------------------------------------------ main thread

    def _receive(self, line: bytes) -> None:
        try:
            message = json.loads(line.decode("utf-8"), parse_constant=_no_constant)
        except ValueError, RecursionError:
            self._reply_error(None, RpcError(PARSE_ERROR, "the line is not valid JSON in UTF-8"))
            return
        request_id = message.get("id") if isinstance(message, dict) else None
        if type(request_id) not in (int, str):
            request_id = None
        try:
            self._dispatch(message, request_id)
        except RpcError as exc:
            if isinstance(message, dict) and "id" not in message and "method" in message:
                print(f"ignored notification: {exc.message}", file=sys.stderr, flush=True)
            else:
                self._reply_error(request_id, exc)

    def _dispatch(self, message, request_id) -> None:
        if not isinstance(message, dict):
            raise RpcError(INVALID_REQUEST, "a message must be one object; batches are not supported")
        method, params = message.get("method"), message.get("params", {})
        if message.get("jsonrpc") != "2.0" or not isinstance(method, str):
            raise RpcError(INVALID_REQUEST, "not a JSON-RPC 2.0 request")
        if not isinstance(params, dict):
            raise invalid_params("params must be an object")
        if method == "$/cancel":
            with self._calls_lock:
                call = self._calls.get(params.get("id"))
            if call:
                call.cancelled.set()
            return
        if request_id is None:
            raise RpcError(INVALID_REQUEST, "the id must be a string or an integer")
        if method == "ping":
            self._channel.send({"id": request_id, "result": self._ping()})
            return
        if method not in METHOD_NAMES:
            raise RpcError(METHOD_NOT_FOUND, f"unknown method {method}")
        call = Call(self._channel, request_id, method, params)
        with self._calls_lock:
            if request_id in self._calls:
                raise RpcError(INVALID_REQUEST, "the id belongs to a call that is still running")
            self._calls[request_id] = call
        self._queue.put(call)

    def _ping(self) -> dict:
        return {
            "service": "ailsa-desk-chem",
            "version": __version__,
            "protocol": PROTOCOL_VERSION,
            "python": ".".join(map(str, sys.version_info[:3])),
            "libraries": _library_versions(),
            "state": self._state,
            "problem": self._problem,
        }

    def _reply_error(self, request_id, error: RpcError) -> None:
        self._channel.send({"id": request_id, "error": error.as_json()})

    # ---------------------------------------------------------------------------- worker thread

    def _work(self) -> None:
        methods = {}
        start = time.monotonic()
        try:
            from .startup import load_methods

            methods = load_methods()
            self._state = "ready"
        except Exception as exc:
            traceback.print_exc()
            self._problem = f"{type(exc).__name__}: {exc}"
            self._state = "failed"
        seconds = round(time.monotonic() - start, 3)
        params = {"state": self._state, "problem": self._problem, "seconds": seconds}
        self._channel.send({"method": "$/ready", "params": params})
        while call := self._queue.get():
            self._run(call, methods)

    def _run(self, call: Call, methods: dict) -> None:
        reply = {}
        try:
            call.progress("start", 0, None)
            if self._problem:
                raise RpcError(UNAVAILABLE, f"the chemistry libraries did not load: {self._problem}")
            reply["result"] = methods[call.method](call.params, call)
        except RpcError as exc:
            reply["error"] = exc.as_json()
        except Exception as exc:
            traceback.print_exc()
            reply["error"] = RpcError(INTERNAL_ERROR, f"{type(exc).__name__}: {exc}").as_json()
        with self._calls_lock:
            del self._calls[call.id]
        self._channel.send({"id": call.id, **reply})


def _no_constant(name: str):
    raise ValueError(f"{name} is not JSON")


def _library_versions() -> dict[str, str]:
    """Versions from the names of the installed distributions, without importing any of them."""
    site = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    wanted, found = ("numpy", "rdkit", "shiftpred"), {}
    for directory in (site, *sys.path):
        try:
            entries = os.listdir(directory or ".")
        except OSError:
            continue
        for entry in entries:
            name, _, version = entry.removesuffix(".dist-info").partition("-")
            if entry.endswith(".dist-info") and name in wanted:
                found.setdefault(name, version)
        if len(found) == len(wanted):
            break
    return found


def main() -> None:
    sys.stderr.reconfigure(encoding="utf-8", errors="backslashreplace")
    # Keep private copies of stdin and stdout for the protocol; the standard ones then lead nowhere and to
    # stderr. Nothing a library prints, not even from C++, can get between the messages. On Windows this
    # also prevents a deadlock: a library that looks at the standard input while it is loaded would wait
    # until the main thread's blocking read of the same pipe returns.
    protocol_in, protocol_out = os.dup(0), os.dup(1)
    nowhere = os.open(os.devnull, os.O_RDONLY)
    os.dup2(nowhere, 0)
    os.close(nowhere)
    os.dup2(2, 1)
    sys.stdout = sys.stderr
    if sys.platform == "win32":
        import msvcrt

        msvcrt.setmode(protocol_in, os.O_BINARY)
        msvcrt.setmode(protocol_out, os.O_BINARY)
    Server(Channel(open(protocol_out, "wb", buffering=0))).run(open(protocol_in, "rb"))
    # Skip the teardown of the interpreter: the worker may still be busy loading libraries.
    sys.stderr.flush()
    os._exit(0)
