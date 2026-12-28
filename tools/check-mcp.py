#!/usr/bin/env python3
"""Compares what our MCP server sends with the official schemas.

    AILSA_DESK_MCP_RECORD=/tmp/record.json cargo test -p desk-ai-check --test mcp record
    uv run --with jsonschema tools/check-mcp.py /tmp/record.json

The schemas are fetched from the specification at a fixed commit.
"""

import json
import sys
import urllib.request

from jsonschema import Draft202012Validator

COMMIT = "450c57594cee209b626f2fa339f621eeb5caec3e"
SOURCE = f"https://raw.githubusercontent.com/modelcontextprotocol/modelcontextprotocol/{COMMIT}/schema"


def schema(revision):
    with urllib.request.urlopen(f"{SOURCE}/{revision}/schema.json", timeout=30) as answer:
        return json.load(answer)


def main():
    record = json.load(open(sys.argv[1], encoding="utf-8"))
    schemas = {True: schema("2026-07-28"), False: schema("2025-11-25")}
    wrong = 0
    for entry in record:
        whole = schemas[entry["modern"]]
        validator = Draft202012Validator({**whole, "$ref": f"#/$defs/{entry['kind']}"})
        problems = [f"{'/'.join(map(str, e.path))}: {e.message[:200]}" for e in validator.iter_errors(entry["message"])]
        wrong += bool(problems)
        print("ok   " if not problems else "WRONG", "2026-07-28" if entry["modern"] else "2025-11-25", entry["kind"])
        for problem in problems:
            print("      ", problem)
    print(f"{len(record)} messages, {wrong} wrong")
    return wrong > 0


if __name__ == "__main__":
    sys.exit(main())
