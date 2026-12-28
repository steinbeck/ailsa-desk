"""Reading LSD's solution files. The files in data/ were written by LSD 3.5.3 for the .lsd files next to them."""

from __future__ import annotations

import pytest
from conftest import DATA, ServiceError

NITRO = (DATA / "nitro.sol").read_text()
IBUPROFEN = (DATA / "ibuprofen.sol").read_text()


def test_charges_two_letter_elements_and_atom_numbers(service):
    result = service.call("lsd.parse_solutions", text=NITRO)
    assert result["complete"] is True
    (solution,) = result["solutions"]
    assert (solution["number"], solution["problem"]) == (1, None)
    assert solution["smiles"] == "O=[N+]([O-])c1ccc(Cl)cc1"
    atoms = {a["id"]: (a["element"], a["h"], a["charge"]) for a in solution["mol"]["atoms"]}
    # The numbers are those of the MULT lines in nitro.lsd.
    assert atoms[7] == ("N", 0, 1)
    assert atoms[9] == ("O", 0, -1)
    assert atoms[10] == ("Cl", 0, 0)
    bonds = {(b["a"], b["b"]): b["order"] for b in solution["mol"]["bonds"]}
    assert bonds[(7, 8)] == 2 and bonds[(7, 9)] == 1 and bonds[(1, 10)] == 1
    assert len(bonds) == 10


def test_many_solutions(service):
    result = service.call("lsd.parse_solutions", text=IBUPROFEN)
    assert result["complete"] is True
    assert [s["number"] for s in result["solutions"]] == list(range(1, 113))
    assert "CC(C)Cc1ccc(C(C)C(=O)O)cc1" in {s["smiles"] for s in result["solutions"]}
    assert service.call("lsd.parse_solutions", text=IBUPROFEN.replace("\n", "\r\n")) == result


def test_every_truncation_is_noticed(service):
    """LSD can be stopped at any byte: only complete solutions may be returned, and never as complete."""
    text = IBUPROFEN[: IBUPROFEN.index("OUTLSD") + 2500]
    whole = service.call("lsd.parse_solutions", text=IBUPROFEN)["solutions"]
    for length in range(IBUPROFEN.index("OUTLSD") + 7, len(text), 7):
        result = service.call("lsd.parse_solutions", text=text[:length])
        assert result["complete"] is False
        assert result["solutions"] == whole[: len(result["solutions"])]


def test_no_solution_is_not_the_same_as_no_search(service):
    header = NITRO[: NITRO.index("OUTLSD")]
    assert service.call("lsd.parse_solutions", text=header + "OUTLSD\n0\n") == {
        "solutions": [],
        "complete": True,
    }
    with pytest.raises(ServiceError) as error:
        service.call("lsd.parse_solutions", text=header)
    assert (error.value.code, error.value.kind) == (-32013, "invalid_solutions")


@pytest.mark.parametrize(
    ("old", "new"),
    [("10 1\n", "10 x\n"), (" 1  N 4 0 3 3  1 ", " 1  N 4 0 3 3 "), ("7 2   0 0", "17 2   0 0")],
)
def test_garbage_is_refused(service, old, new):
    assert old in NITRO
    with pytest.raises(ServiceError) as error:
        service.call("lsd.parse_solutions", text=NITRO.replace(old, new, 1))
    assert error.value.kind == "invalid_solutions"


def test_an_impossible_solution_is_marked(service):
    wrong = NITRO.replace(" 1  N 4 0 3 3  1 ", " 1  N 4 0 3 3  0 ")
    (solution,) = service.call("lsd.parse_solutions", text=wrong)["solutions"]
    assert solution["smiles"] is None
    assert "valence" in solution["problem"]
