"""Errors that reach the client as JSON-RPC error objects with a stable code."""

from __future__ import annotations

PARSE_ERROR = -32700
INVALID_REQUEST = -32600
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
INTERNAL_ERROR = -32603
CANCELLED = -32800
UNAVAILABLE = -32010
INVALID_STRUCTURE = -32011
INVALID_SMARTS = -32012
INVALID_SOLUTIONS = -32013

# error.data.kind: the same information as a readable, equally stable word
KINDS = {
    PARSE_ERROR: "parse_error",
    INVALID_REQUEST: "invalid_request",
    METHOD_NOT_FOUND: "method_not_found",
    INVALID_PARAMS: "invalid_params",
    INTERNAL_ERROR: "internal_error",
    CANCELLED: "cancelled",
    UNAVAILABLE: "unavailable",
    INVALID_STRUCTURE: "invalid_structure",
    INVALID_SMARTS: "invalid_smarts",
    INVALID_SOLUTIONS: "invalid_solutions",
}


class RpcError(Exception):
    """An expected failure. ``where`` names the offending parameter, e.g. ``mols[3]``."""

    def __init__(self, code: int, message: str, where: str | None = None):
        super().__init__(message)
        self.code = code
        self.message = message
        self.where = where

    def as_json(self) -> dict:
        data = {"kind": KINDS[self.code]}
        if self.where:
            data["where"] = self.where
        return {"code": self.code, "message": self.message, "data": data}


def invalid_params(message: str, where: str | None = None) -> RpcError:
    return RpcError(INVALID_PARAMS, message, where)
