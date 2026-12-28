"""The JSON-RPC layer: replies, errors, progress, cancellation, and a clean output stream."""

from __future__ import annotations

import subprocess
import sys

import pytest
from conftest import PROJECT, TIMEOUT, Service, ServiceError, runtime_directory

IBUPROFEN = {"smiles": "CC(C)Cc1ccc(cc1)C(C)C(=O)O"}


def test_ping_answers_before_the_libraries_are_loaded(fresh_service):
    fresh_service.request("ping")
    first = fresh_service.next()
    assert first["id"] == 1, "the first message must be the reply, not the $/ready notification"
    result = first["result"]
    assert result["service"] == "ailsa-desk-chem"
    assert result["protocol"] == 1
    assert result["state"] == "loading"
    assert result["libraries"] == {"numpy": "2.5.5", "rdkit": "2026.9.3", "shiftpred": "1.2.0"}
    ready = fresh_service.next()
    assert ready["method"] == "$/ready"
    assert ready["params"]["state"] == "ready"
    assert fresh_service.call("ping")["state"] == "ready"


def test_ping_overtakes_a_running_call(service):
    long_call = service.request("predict.c13", mols=[IBUPROFEN] * 2000)
    ping = service.request("ping")
    message = service.next()
    while message.get("id") != ping:
        assert message.get("id") != long_call, "ping had to wait for the prediction"
        message = service.next()
    assert len(service.reply(long_call)["result"]["predictions"]) == 2000


def test_long_calls_report_progress(service):
    service.notifications.clear()
    request = service.request("predict.c13", mols=[IBUPROFEN] * 2000)
    service.reply(request)
    reports = [n["params"] for n in service.notifications if n["method"] == "$/progress"]
    steps = [r["done"] for r in reports if r["stage"] == "predict"]
    assert all(r["id"] == request for r in reports)
    assert steps == sorted(steps) and steps[-1] < 2000
    assert {r["total"] for r in reports if r["stage"] == "predict"} == {2000}


@pytest.mark.parametrize("queued", [False, True])
def test_cancel(service, queued):
    first = service.request("predict.c13", mols=[IBUPROFEN] * (50 if queued else 100_000))
    target = service.request("predict.c13", mols=[IBUPROFEN]) if queued else first
    service.send({"method": "$/cancel", "params": {"id": target}})
    if queued:
        assert "result" in service.reply(first)
    error = service.reply(target)["error"]
    assert (error["code"], error["data"]["kind"]) == (-32800, "cancelled")
    assert service.call("mol.from_smiles", smiles="C")["formula"] == "CH4"


def test_cancel_of_an_unknown_call_is_ignored(service):
    service.send({"method": "$/cancel", "params": {"id": "never used"}})
    assert service.call("ping")["state"] == "ready"


@pytest.mark.parametrize(
    ("line", "code"),
    [
        (b"{not json}", -32700),
        (b'{"jsonrpc":"2.0","id":1,"method":"ping","params":{"x":NaN}}', -32700),
        (b'{"jsonrpc":"2.0","id":1,"method":"\xff"}', -32700),
        (b"[" * 200_000, -32700),
        (b"[]", -32600),
        (b"17", -32600),
        (b'{"id":1,"method":"ping"}', -32600),
        (b'{"jsonrpc":"2.0","id":null,"method":"ping"}', -32600),
        (b'{"jsonrpc":"2.0","id":1.5,"method":"ping"}', -32600),
        (b'{"jsonrpc":"2.0","id":[1],"method":"ping"}', -32600),
    ],
)
def test_malformed_messages(service, line, code):
    service.write(line + b"\n")
    message = service.next()
    assert message["error"]["code"] == code
    assert service.call("ping")["state"] == "ready"


def test_unknown_method_and_wrong_parameters(service):
    with pytest.raises(ServiceError) as error:
        service.call("mol.explode")
    assert (error.value.code, error.value.kind) == (-32601, "method_not_found")
    service.send({"id": "a", "method": "ping", "params": [1]})
    assert service.reply("a")["error"]["code"] == -32602
    with pytest.raises(ServiceError) as error:
        service.call("mol.from_smiles", smiles=5)
    assert (error.value.code, error.value.kind, error.value.where) == (-32602, "invalid_params", "smiles")


def test_an_id_cannot_be_used_twice_at_the_same_time(service):
    service.send({"id": "twice", "method": "predict.c13", "params": {"mols": [IBUPROFEN] * 500}})
    service.send({"id": "twice", "method": "mol.from_smiles", "params": {"smiles": "C"}})
    replies = [service.reply("twice"), service.reply("twice")]
    assert sorted("error" in r for r in replies) == [False, True]


def test_notifications_get_no_reply(service):
    service.send({"method": "mol.from_smiles", "params": {"smiles": "C"}})
    service.send({"method": "unknown"})
    assert service.call("ping")["state"] == "ready"


def test_blank_lines_and_windows_line_ends(service):
    service.write(b'\r\n\n{"jsonrpc":"2.0","id":"crlf","method":"ping"}\r\n')
    assert service.reply("crlf")["result"]["state"] == "ready"


def test_every_line_is_one_message_ending_in_a_plain_newline(service):
    service.call(
        "mol.to_sdf",
        records=[{"mol": {"smiles": "CO"}, "name": "Äthanol\u2028 α", "fields": {"x": "é\r\ny"}}],
    )
    assert all(line.endswith(b"\n") and not line.endswith(b"\r\n") for line in service.lines)
    assert all(line.isascii() for line in service.lines)


def test_calls_sent_before_the_end_of_input_are_finished(fresh_service):
    request = fresh_service.request("mol.from_smiles", smiles="CCO")
    fresh_service.process.stdin.close()
    assert fresh_service.reply(request)["result"]["formula"] == "C2H6O"
    assert fresh_service.process.wait(TIMEOUT) == 0


def test_the_service_ends_when_nobody_reads_any_more():
    default = Service(runtime_directory())
    command, directory = default.process.args, runtime_directory() or PROJECT
    default.close()
    process = subprocess.Popen(
        command, cwd=directory, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL
    )
    process.stdin.write(b'{"jsonrpc":"2.0","id":1,"method":"ping"}\n')
    process.stdin.flush()
    process.stdout.readline()
    process.stdout.close()
    # The input stays open, as after a crash of the application whose handle another process inherited.
    assert process.wait(TIMEOUT) == 0
    process.stdin.close()


NOISE = """
import ctypes, os, sys
from ailsa_desk_chem import server, startup
def load():
    print("from print")
    os.write(1, b"from the file descriptor\\n")
    if sys.platform != "win32":
        libc = ctypes.CDLL(None)
        libc.puts(b"from C")
        libc.fflush(None)
    return {}
startup.load_methods = load
server.main()
"""


def test_output_of_libraries_goes_to_stderr():
    if runtime_directory():
        command = [Service(runtime_directory()).process.args[0], "-I", "-B", "-c", NOISE]
    else:
        command = [sys.executable, "-B", "-c", NOISE]
    noisy = Service(command=command, cwd=runtime_directory() or PROJECT)
    assert noisy.next()["method"] == "$/ready"
    assert noisy.call("ping")["state"] == "ready"
    assert noisy.close() == 0
    output = b"".join(noisy.errors)
    assert b"from print" in output and b"from the file descriptor" in output
    if sys.platform != "win32":
        assert b"from C" in output


def test_a_failed_start_is_reported_and_ping_still_works():
    broken = (
        "from ailsa_desk_chem import server, startup\nstartup.load_methods = lambda: 1 / 0\nserver.main()"
    )
    failing = Service(command=[sys.executable, "-B", "-c", broken], cwd=PROJECT)
    assert failing.next()["params"]["state"] == "failed"
    ping = failing.call("ping")
    assert ping["state"] == "failed" and "ZeroDivisionError" in ping["problem"]
    with pytest.raises(ServiceError) as error:
        failing.call("mol.from_smiles", smiles="C")
    assert (error.value.code, error.value.kind) == (-32010, "unavailable")
    failing.close()


def test_the_server_knows_exactly_the_methods_that_exist():
    from ailsa_desk_chem.methods import METHODS
    from ailsa_desk_chem.server import METHOD_NAMES

    assert set(METHODS) == METHOD_NAMES
