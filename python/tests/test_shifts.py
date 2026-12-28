"""Prediction of 13C shifts and ranking of candidates."""

from __future__ import annotations

import json
import math

import pytest
from conftest import DATA, PROJECT, ServiceError
from rdkit import Chem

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


# nmrXiv S3041, doi:10.57992/nmrxiv.p232.s3041, CC BY 4.0: shifts in CDCl3, assigned by hand from the 2D spectra.
# Both structures are solutions of LSD for the same correlations; they differ in the orientation of the furan ring.
S3041 = {
    2: 199.95, 3: 117.32, 4: 107.20, 5: 142.80, 7: 163.11, 8: 29.43, 9: 47.54, 10: 17.83, 11: 38.13, 12: 14.57,
    13: 28.54, 14: 30.73, 15: 57.93, 16: 19.70,
}  # fmt: skip
S3041_RIGHT = ({"smiles": "O=C1c2ccoc2CC2(C)C(C)CCC12C"}, S3041)
S3041_WRONG = ({"smiles": "O=C1c2occc2CC2(C)C(C)CCC12C"}, {**S3041, 3: 163.11, 4: None, 6: 107.20, 7: 117.32})


def usual_table() -> dict:
    return json.loads((PROJECT / "ailsa_desk_chem" / "usual.json").read_text(encoding="utf-8"))


def test_usual_deviations_belong_to_the_model_and_grow_with_the_level(service):
    table = usual_table()
    model = service.call("predict.c13", mols=[])["model"]
    assert {k: model[k] for k in ("name", "version", "sha256")} == table["model"]
    assert table["source"]["structures"] >= 1000 and table["source"]["sha256"]
    assert sum(x["structures"] for x in table["structures"]) == table["source"]["structures"]
    for values in [x["deviation"] for x in table["atoms"]] + [x["mae"] for x in table["structures"]]:
        assert 0 < values["50"] < values["90"] < values["95"] < values["99"]


def test_usual_deviation_of_each_kind_of_carbon(service):
    expected = {(x["hybridisation"], x["status"]): x["deviation"]["95"] for x in usual_table()["atoms"]}
    mols = [{"smiles": x["smiles"]} for x in json.loads((DATA / "reference.json").read_text())]
    seen = set()
    for mol, prediction in zip(mols, service.call("predict.c13", mols=mols)["predictions"], strict=True):
        atoms = Chem.MolFromSmiles(mol["smiles"]).GetAtoms()
        for row in prediction:
            sp3 = str(atoms[row["atom"] - 1].GetHybridization()) == "SP3"
            kind = ("sp3" if sp3 else "sp2 or sp", row["status"])
            assert row["usual95"] == expected.get(kind)
            seen.add(kind)
    assert seen >= expected.keys()


def rank_one(service, case) -> tuple[dict, dict]:
    structure, shifts = case
    observed = [{"atom": a, "shift": s} for a, s in shifts.items() if s is not None]
    result = service.call("rank.candidates", candidates=[structure], observed=observed, solvent="CDCl3")
    (entry,) = result["ranking"]
    assert entry["compared"] == 14
    counted = sum(abs(a["error"]) > a["usual95"] for a in entry["atoms"])
    assert entry["outside_usual95"] == counted
    return entry, result


def test_a_right_structure_with_poor_predictions_is_not_unusual(service):
    """The model's own intervals miss 6 of the 14 carbons; the hints of the application must stay silent."""
    entry, result = rank_one(service, S3041_RIGHT)
    missed = [a for a in entry["atoms"] if not a["interval90"][0] <= a["observed"] <= a["interval90"][1]]
    assert len(missed) == 6 and entry["mae"] == pytest.approx(1.93, abs=0.01)
    assert entry["mae"] < result["usual_mae95"]
    assert entry["outside_usual95"] <= result["usual_outside95"]


def test_a_wrong_structure_is_unusual(service):
    entry, result = rank_one(service, S3041_WRONG)
    assert entry["mae"] == pytest.approx(5.46, abs=0.01)
    assert entry["mae"] > result["usual_mae95"]
    assert entry["outside_usual95"] > result["usual_outside95"]


def test_usual_values_depend_on_the_number_of_carbons(service):
    def limits(count):
        observed = [{"shift": 20.0 + i} for i in range(count)]
        result = service.call("rank.candidates", candidates=[{"smiles": "C" * count}], observed=observed)
        return result["usual_mae95"], result["usual_outside95"]

    for row in usual_table()["structures"]:
        count = row["carbons_from"]
        assert limits(count) == (row["mae"]["95"], int(row["share_outside"]["95"] * count + 1e-9))
    assert limits(9) != limits(10)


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
    assert last["outside_usual95"] == 0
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
