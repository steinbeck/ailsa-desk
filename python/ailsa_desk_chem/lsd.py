"""Structures from the solution file that LSD writes for its companion program outlsd.

The record layout was taken from ``ailsa/lsd/analyzer.py`` (https://github.com/steinbeck/ailsa, MIT,
Christoph Steinbeck) and checked against files written by LSD 3.5.3. After the line ``OUTLSD`` each
solution starts with ``<atoms> <number>``, followed by one line per atom::

    1  N 4 0 3 3  1   5 2   9 1  10 1   0 0

that is: status, element, valence, hydrogens, two neighbour counts, charge, and up to four pairs of
neighbour and bond order. The atoms are listed in the order of LSD's atom numbers. A single ``0``
ends the file; it is missing when LSD was stopped.
"""

from __future__ import annotations

from collections.abc import Iterator

from .errors import INVALID_SOLUTIONS, RpcError


def solutions(text: str) -> Iterator[dict]:
    """``{"number", "atoms", "bonds"}`` of each complete solution; the last item is ``{"complete": bool}``."""
    rows = text.splitlines()
    if rows and not text.endswith(("\n", "\r")) and rows[-1].strip() != "0":
        rows.pop()  # LSD was stopped while it wrote this line
    lines = iter(enumerate(rows, start=1))
    for _, line in lines:
        if line.strip() == "OUTLSD":
            break
    else:
        raise RpcError(
            INVALID_SOLUTIONS, "the text has no OUTLSD section, so LSD did not start to search", "text"
        )
    for number, line in lines:
        fields = line.split()
        if fields == ["0"]:
            yield {"complete": True}
            return
        if not fields:
            continue
        try:
            count, solution = (int(x) for x in fields)
            if count < 1:
                raise ValueError
        except ValueError:
            raise RpcError(
                INVALID_SOLUTIONS, f"line {number}: expected the start of a solution", "text"
            ) from None
        atoms, bonds = [], {}
        for number, line in lines:
            try:
                atom, neighbours = _atom(line.split())
                if any(not 1 <= n <= count or n == len(atoms) + 1 for n, _ in neighbours):
                    raise ValueError
            except ValueError, IndexError:
                raise RpcError(INVALID_SOLUTIONS, f"line {number}: expected an atom", "text") from None
            me = len(atoms) + 1
            atoms.append({"id": me, **atom})
            for neighbour, order in neighbours:
                bonds.setdefault((min(me, neighbour), max(me, neighbour)), order)
            if len(atoms) == count:
                yield {
                    "number": solution,
                    "atoms": atoms,
                    "bonds": [{"a": a, "b": b, "order": order} for (a, b), order in sorted(bonds.items())],
                }
                break
    yield {"complete": False}


def _atom(fields: list[str]) -> tuple[dict, list[tuple[int, int]]]:
    if fields[0] != "1" or len(fields) != 15:
        raise ValueError
    pairs = [(int(fields[i]), int(fields[i + 1])) for i in range(7, 15, 2)]
    atom = {"element": fields[1], "h": int(fields[3]), "charge": int(fields[6])}
    return atom, [p for p in pairs if p[0] != 0]
