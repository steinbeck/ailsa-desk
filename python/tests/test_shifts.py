"""Prediction of 13C shifts and ranking of candidates."""

from __future__ import annotations

import json
import math

import pytest
from conftest import DATA, ServiceError

# Measured in CDCl3; Fulmer et al., Organometallics 2010, 29, 2176 (doi:10.1021/om100106e), table 2.
MEASURED = [
    ("CC(=O)OCC", {1: 21.04, 2: 171.36, 5: 60.49, 6: 14.19}),  # ethyl acetate
    ("CCO", {1: 18.41, 2: 58.28}),  # ethanol
    ("Cc1ccccc1", {1: 21.46, 2: 137.89, 3: 129.07, 4: 128.26, 5: 125.33}),  # toluene
    ("CC(C)=O", {1: 30.92, 2: 207.07}),  # acetone
    ("C1COCCO1", {1: 67.14}),  # 1,4-dioxane
    ("CC#N", {1: 1.89, 2: 116.43}),  # acetonitrile
]
IBUPROFEN_SHIFTS = {
    1: 181.0, 2: 140.8, 3: 136.9, 4: 127.3, 5: 127.3, 6: 129.4, 7: 129.4, 8: 45.0, 9: 44.9, 10: 30.1,
    11: 22.4, 12: 22.4, 13: 18.1,
}  # fmt: skip


def test_predictions_agree_with_measurements(service):
    mols = [{"smiles": s} for s, _ in MEASURED]
    result = service.call("predict.c13", mols=mols, solvent="CDCl3")
    assert result["solvent"] == "CDCl3"
    assert result["model"]["name"] == "shiftpred" and result["model"]["version"] == "1.2.0"
    for (smiles, measured), prediction in zip(MEASURED, result["predictions"], strict=True):
        shifts = {a["atom"]: a["shift"] for a in prediction}
        for atom, shift in measured.items():
            assert shifts[atom] == pytest.approx(shift, abs=2.0), (smiles, atom)
        for a in prediction:
            assert a["interval90"][0] < a["shift"] < a["interval90"][1] and a["sigma"] > 0


def test_predictions_equal_the_pytorch_original(service):
    """data/reference.json was written by shiftpred 1.2.0 with PyTorch (see tools/chem-evaluation/reference.py)."""
    reference = json.loads((DATA / "reference.json").read_text())
    worst_shift = worst_sigma = 0.0
    for solvent in {x["solvent"] for x in reference}:
        items = [x for x in reference if x["solvent"] == solvent]
        result = service.call("predict.c13", mols=[{"smiles": x["smiles"]} for x in items], solvent=solvent)
        for item, prediction in zip(items, result["predictions"], strict=True):
            assert [a["atom"] for a in prediction] == item["atom"]
            assert [a["status"] for a in prediction] == item["status"]
            worst_shift = max(
                worst_shift, *(abs(a["shift"] - b) for a, b in zip(prediction, item["shift"], strict=True))
            )
            worst_sigma = max(
                worst_sigma, *(abs(a["sigma"] - b) for a, b in zip(prediction, item["sigma"], strict=True))
            )
    assert len(reference) >= 60
    # The service rounds shifts to 0.01 ppm and sigmas to 0.001 ppm.
    assert worst_shift <= 0.0051
    assert worst_sigma <= 0.00051


def test_solvents(service):
    def shift(solvent):
        return service.call("predict.c13", mols=[{"smiles": "OC(=O)c1ccccc1"}], solvent=solvent)[
            "predictions"
        ][0][0]

    assert shift("DMSO-d6") == shift("dmso") != shift(None)
    with pytest.raises(ServiceError) as error:
        shift("tetrahydrofuran")
    assert (error.value.kind, error.value.where) == ("invalid_params", "solvent")


def test_unusual_environments_are_marked(service):
    prediction = service.call("predict.c13", mols=[{"smiles": "C[Si](C)(C)C#CB(F)F"}])["predictions"][0]
    assert {a["status"] for a in prediction} <= {"ok", "low_support", "unknown_environment"}
    assert any(a["status"] != "ok" for a in prediction)
    assert service.call("predict.c13", mols=[{"smiles": "O"}, {"smiles": "C"}])["predictions"][0] == []


def test_ranking_of_lsd_solutions(service):
    """From the solution file to the right structure on rank 1, compared atom by atom."""
    text = (DATA / "ibuprofen.sol").read_text()
    candidates = [s["mol"] for s in service.call("lsd.parse_solutions", text=text)["solutions"]]
    observed = [{"atom": a, "shift": s} for a, s in IBUPROFEN_SHIFTS.items()]
    result = service.call(
        "rank.candidates", candidates=candidates, observed=observed, solvent="CDCl3", details=2
    )
    ranking = result["ranking"]
    assert result["rejected"] == []
    assert ranking[0]["inchikey"] == "HEFNNWSXXWATRW-UHFFFAOYSA-N"  # ibuprofen
    assert ranking[0]["mae"] < 0.5 and ranking[0]["compared"] == 13
    assert [e["rank"] for e in ranking] == list(range(1, len(ranking) + 1))
    evidence = [e["log_evidence"] for e in ranking]
    assert evidence == sorted(evidence, reverse=True) and evidence[0] - evidence[1] > 1
    assert sum(e["posterior"] for e in ranking) == pytest.approx(1)
    # Every solution is accounted for exactly once.
    seen = [i for e in ranking for i in (e["candidate"], *e["same_structure"])]
    assert sorted(seen) == list(range(len(candidates)))
    assert [e["atoms"] is not None for e in ranking] == [e["rank"] <= 2 for e in ranking]
    rows = {a["atom"]: a for a in ranking[0]["atoms"]}
    assert {n: r["observed"] for n, r in rows.items()} == IBUPROFEN_SHIFTS
    for row in rows.values():
        assert row["error"] == pytest.approx(row["predicted"] - row["observed"], abs=0.011)
    assert rows[ranking[0]["worst_atom"]]["error"] in (ranking[0]["max_error"], -ranking[0]["max_error"])


def test_the_best_numbering_represents_a_structure(service):
    def ethanol(ch3, ch2):
        return {
            "atoms": [
                {"id": ch3, "element": "C", "h": 3}, {"id": ch2, "element": "C", "h": 2}, {"id": 3, "element": "O", "h": 1},
            ],
            "bonds": [{"a": ch3, "b": ch2, "order": 1}, {"a": ch2, "b": 3, "order": 1}],
        }  # fmt: skip

    observed = [{"atom": 1, "shift": 58.3}, {"atom": 2, "shift": 18.4}]
    candidates = [ethanol(1, 2), ethanol(2, 1)]
    (entry,) = service.call("rank.candidates", candidates=candidates, observed=observed)["ranking"]
    assert (entry["candidate"], entry["same_structure"]) == (1, [0])
    assert entry["mae"] < 2


def test_peak_list_without_assignment(service):
    observed = [{"shift": s, "h": h} for s, h in ((18.4, 3), (58.3, 2))]
    candidates = [{"smiles": "COC"}, {"smiles": "CCO"}]
    ranking = service.call("rank.candidates", candidates=candidates, observed=observed)["ranking"]
    assert [e["smiles"] for e in ranking] == ["CCO", "COC"]
    assert [(a["atom"], a["observed"]) for a in ranking[0]["atoms"]] == [(1, 18.4), (2, 58.3)]


def test_impossible_and_carbon_free_candidates_do_not_stop_the_ranking(service):
    pentavalent = {
        "atoms": [{"id": i, "element": "C", "h": 3 if i > 1 else 0} for i in range(1, 7)],
        "bonds": [{"a": 1, "b": i, "order": 1} for i in range(2, 7)],
    }
    candidates = [pentavalent, {"smiles": "O"}, {"smiles": "CO"}]
    result = service.call("rank.candidates", candidates=candidates, observed=[{"shift": 50.4}])
    assert [r["candidate"] for r in result["rejected"]] == [0]
    assert "valence" in result["rejected"][0]["problem"]
    first, last = result["ranking"]
    assert (first["candidate"], last["candidate"]) == (2, 1)
    assert last["log_evidence"] is None and last["mae"] is None and last["compared"] == 0
    assert math.isclose(first["posterior"], 1)


@pytest.mark.parametrize(
    ("params", "where"),
    [
        ({"candidates": [], "observed": [{"shift": 1}]}, "candidates"),
        ({"candidates": [{"smiles": "C"}], "observed": []}, "observed"),
        ({"candidates": [{"smiles": "C"}], "observed": [{"shift": "1"}]}, "observed[0]"),
        ({"candidates": [{"smiles": "C"}], "observed": [{"shift": 1, "h": 7}]}, "observed[0]"),
        ({"candidates": [{"smiles": "CC"}], "observed": [{"shift": 1, "atom": 1}, {"shift": 1}]}, "observed"),
        (
            {
                "candidates": [{"smiles": "CC"}],
                "observed": [{"shift": 1, "atom": 1}, {"shift": 2, "atom": 1}],
            },
            "observed",
        ),
        ({"candidates": [{}], "observed": [{"shift": 1}]}, "candidates[0]"),
    ],
)
def test_wrong_ranking_parameters(service, params, where):
    with pytest.raises(ServiceError) as error:
        service.call("rank.candidates", **params)
    assert (error.value.kind, error.value.where) == ("invalid_params", where)
