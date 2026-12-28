"""Reading, describing, drawing, exporting and searching structures.

Names, formulas and InChIKeys of the compounds are those of PubChem.
"""

from __future__ import annotations

import math

import pytest
from conftest import ServiceError
from rdkit import Chem

COMPOUNDS = [
    ("caffeine", "Cn1c(=O)c2c(ncn2C)n(C)c1=O", "C8H10N4O2", "RYYVLZVUVIJVGH-UHFFFAOYSA-N"),
    ("aspirin", "CC(=O)Oc1ccccc1C(=O)O", "C9H8O4", "BSYNRYMUTXBXSQ-UHFFFAOYSA-N"),
    ("alanine (L)", "C[C@H](N)C(=O)O", "C3H7NO2", "QNAYBMKLOCPYGJ-REOHCLBHSA-N"),
    ("camphor", "CC1(C)C2CCC1(C)C(=O)C2", "C10H16O", "DSSYKIVIOFKYAU-UHFFFAOYSA-N"),
    ("nitrobenzene", "O=[N+]([O-])c1ccccc1", "C6H5NO2", "LQNUZADURLCDLV-UHFFFAOYSA-N"),
    ("indole", "c1ccc2[nH]ccc2c1", "C8H7N", "SIKJAQJRHWYJAI-UHFFFAOYSA-N"),
    ("pyridinium", "c1cc[nH+]cc1", "C5H6N+", "JUJWROOIHBZHMG-UHFFFAOYSA-O"),
    ("dimethyl sulfoxide", "CS(C)=O", "C2H6OS", "IAZDPXIOMUYVGZ-UHFFFAOYSA-N"),
]


@pytest.mark.parametrize(("name", "smiles", "formula", "inchikey"), COMPOUNDS, ids=[c[0] for c in COMPOUNDS])
def test_identity_does_not_depend_on_the_input_form(service, name, smiles, formula, inchikey):
    result = service.call("mol.from_smiles", smiles=smiles)
    assert (result["formula"], result["inchikey"]) == (formula, inchikey)
    assert result["smiles"] == Chem.CanonSmiles(smiles)
    from_block = service.call("mol.from_molblock", molblock=result["molblock"])
    assert (from_block["smiles"], from_block["inchikey"]) == (result["smiles"], inchikey)
    # Atoms and bonds alone describe the constitution, so only the stereo layer may be lost.
    constitution = {"atoms": result["atoms"], "bonds": result["bonds"]}
    from_graph = service.call("mol.layout", mol=constitution)
    assert from_graph["formula"] == formula
    assert from_graph["inchikey"].split("-")[0] == inchikey.split("-")[0]
    assert from_graph["smiles"] == Chem.CanonSmiles(smiles.replace("@", ""))


@pytest.mark.parametrize(("name", "smiles", "formula", "inchikey"), COMPOUNDS, ids=[c[0] for c in COMPOUNDS])
def test_inchi_as_input(service, name, smiles, formula, inchikey):
    inchi = service.call("mol.from_smiles", smiles=smiles)["inchi"]
    result = service.call("mol.layout", mol={"inchi": inchi})
    assert (result["formula"], result["inchikey"], result["inchi"]) == (formula, inchikey, inchi)
    assert result["smiles"] == Chem.CanonSmiles(smiles)
    assert sorted(a["id"] for a in result["atoms"]) == list(range(1, len(result["atoms"]) + 1))


@pytest.mark.parametrize(
    ("inchi", "smiles"),
    [
        ("InChI=1S/C2H5NO/c1-2(3)4/h1H3,(H2,3,4)", "CC(N)=O"),  # acetamide
        (
            "InChI=1S/C8H9NO2/c1-6(10)9-7-2-4-8(11)5-3-7/h2-5,11H,1H3,(H,9,10)",
            "CC(=O)Nc1ccc(O)cc1",
        ),  # paracetamol
        ("InChI=1S/C6H11NO/c8-6-4-2-1-3-5-7-6/h1-5H2,(H,7,8)", "O=C1CCCCCN1"),  # caprolactam
        ("InChI=1S/CH4N2O/c2-1(3)4/h(H4,2,3,4)", "NC(N)=O"),  # urea
    ],
)
def test_amides_from_inchi_are_drawn_as_amides(service, inchi, smiles):
    result = service.call("mol.layout", mol={"inchi": inchi})
    assert (result["smiles"], result["inchi"]) == (smiles, inchi)


def test_description_of_para_xylene(service):
    result = service.call("mol.from_smiles", smiles="Cc1ccc(C)cc1")
    assert [a["id"] for a in result["atoms"]] == list(range(1, 9))
    assert [a["h"] for a in result["atoms"]] == [3, 0, 1, 1, 0, 3, 1, 1]
    assert [a["symmetry"] for a in result["atoms"]] == [1, 2, 3, 3, 2, 1, 3, 3]
    assert [a["aromatic"] for a in result["atoms"]] == [False, True, True, True, True, False, True, True]
    assert sum(b["aromatic"] for b in result["bonds"]) == 6
    assert sorted(b["order"] for b in result["bonds"]) == [1, 1, 1, 1, 1, 2, 2, 2]
    lengths = []
    place = {a["id"]: (a["x"], a["y"]) for a in result["atoms"]}
    for bond in result["bonds"]:
        lengths.append(math.dist(place[bond["a"]], place[bond["b"]]))
    assert min(lengths) > 1.4 and max(lengths) < 1.6
    assert min(math.dist(p, q) for i, p in place.items() for j, q in place.items() if i < j) > 1.0


def test_coordinates_of_a_molblock_are_kept_until_a_new_layout_is_requested(service):
    block = service.call("mol.from_smiles", smiles="CCO")["molblock"]
    moved = Chem.MolFromMolBlock(block)
    for i, (x, y) in enumerate([(10.0, 0.0), (11.5, 0.0), (12.0, 1.4)]):
        moved.GetConformer().SetAtomPosition(i, (x, y, 0.0))
    given = service.call("mol.from_molblock", molblock=Chem.MolToMolBlock(moved))
    assert [(a["x"], a["y"]) for a in given["atoms"]] == [(10.0, 0.0), (11.5, 0.0), (12.0, 1.4)]
    new = service.call("mol.layout", mol={"molblock": Chem.MolToMolBlock(moved)})
    assert [(a["x"], a["y"]) for a in new["atoms"]] != [(10.0, 0.0), (11.5, 0.0), (12.0, 1.4)]


@pytest.mark.parametrize("smiles", ["C[C@H](N)C(=O)O", "C[C@@H](N)C(=O)O", "CC1(C)[C@@H]2CC[C@@]1(C)C(=O)C2"])
def test_a_drawing_from_atoms_and_bonds_shows_the_configuration(service, smiles):
    """Rebuild the structure only from what a client draws: positions, bonds and wedges."""
    drawn = service.call("mol.from_smiles", smiles=smiles)
    assert any(b["wedge"] for b in drawn["bonds"])
    lines = ["", "", "", f"{len(drawn['atoms']):3}{len(drawn['bonds']):3}  0  0  1  0  0  0  0  0999 V2000"]
    lines += [f"{a['x']:10.4f}{a['y']:10.4f}    0.0000 {a['element']:3} 0  0" for a in drawn["atoms"]]
    wedge = {None: 0, "up": 1, "down": 6}
    lines += [f"{b['a']:3}{b['b']:3}{b['order']:3}{wedge[b['wedge']]:3}" for b in drawn["bonds"]]
    assert Chem.MolToSmiles(Chem.MolFromMolBlock("\n".join([*lines, "M  END"]))) == Chem.CanonSmiles(smiles)


def test_no_wedge_without_a_configuration(service):
    result = service.call("mol.from_smiles", smiles="CC(N)C(=O)O")
    assert {b["wedge"] for b in result["bonds"]} == {None}


def test_explicit_hydrogens_are_folded_and_the_other_atoms_keep_their_numbers(service):
    mol = Chem.AddHs(Chem.MolFromSmiles("CO"))
    order = [2, 0, 3, 4, 1, 5]  # H, C, H, H, O, H
    block = Chem.MolToMolBlock(Chem.RenumberAtoms(mol, order))
    atoms = service.call("mol.from_molblock", molblock=block)["atoms"]
    assert [(a["id"], a["element"], a["h"]) for a in atoms] == [(2, "C", 3), (5, "O", 1)]


def test_atom_ids_of_the_client_survive(service):
    graph = {
        "atoms": [{"id": 70, "element": "O", "h": 1}, {"id": 5, "element": "C", "h": 3, "charge": 0}],
        "bonds": [{"a": 5, "b": 70, "order": 1}],
    }
    result = service.call("mol.layout", mol=graph)
    assert [(a["id"], a["element"], a["symmetry"]) for a in result["atoms"]] == [(70, "O", 70), (5, "C", 5)]
    assert [(b["a"], b["b"]) for b in result["bonds"]] == [(5, 70)]
    again = service.call("mol.layout", mol=result)
    assert [a["id"] for a in again["atoms"]] == [70, 5]


@pytest.mark.parametrize(
    ("method", "params", "kind", "where"),
    [
        ("mol.from_smiles", {"smiles": "C1CC"}, "invalid_structure", "smiles"),
        ("mol.from_smiles", {"smiles": ""}, "invalid_structure", "smiles"),
        ("mol.from_smiles", {"smiles": "CC(C)(C)(C)C"}, "invalid_structure", "smiles"),
        ("mol.from_smiles", {"smiles": "c1cccc1"}, "invalid_structure", "smiles"),
        ("mol.from_smiles", {"smiles": "C" * 1000}, "invalid_structure", "smiles"),
        ("mol.from_molblock", {"molblock": "no molblock"}, "invalid_structure", "molblock"),
        (
            "mol.from_molblock",
            {"molblock": "\n\n\n  0  0  0  0  0  0  0  0  0  0999 V3000\nM  END\n"},
            "invalid_structure",
            "molblock",
        ),
        ("mol.layout", {"mol": {"inchi": "InChI=1S/C2H6O/c1-2-9/h3H,2H2,1H3"}}, "invalid_structure", "mol"),
        ("mol.layout", {"mol": {"inchi": "ethanol"}}, "invalid_structure", "mol"),
        ("mol.layout", {"mol": {"inchi": ""}}, "invalid_structure", "mol"),
        ("mol.layout", {"mol": {"inchi": "InChI=1S//"}}, "invalid_structure", "mol"),
        ("mol.layout", {"mol": {"inchi": None}}, "invalid_params", "mol"),
        ("mol.layout", {}, "invalid_params", "mol"),
        ("mol.layout", {"mol": {"atoms": [], "bonds": []}}, "invalid_params", "mol"),
        (
            "mol.layout",
            {"mol": {"atoms": [{"id": 1, "element": "Xx", "h": 0}], "bonds": []}},
            "invalid_params",
            "mol.atoms[0]",
        ),
        (
            "mol.layout",
            {"mol": {"atoms": [{"id": 1, "element": "C", "h": 5}], "bonds": []}},
            "invalid_params",
            "mol.atoms[0]",
        ),
        (
            "mol.layout",
            {"mol": {"atoms": [{"id": 1, "element": "C", "h": 4}], "bonds": [{"a": 1, "b": 2, "order": 1}]}},
            "invalid_params",
            "mol.bonds[0]",
        ),
        ("mol.substructure", {"smarts": "[C", "mols": []}, "invalid_smarts", "smarts"),
        (
            "mol.substructure",
            {"smarts": "C", "mols": [{"smiles": "C"}, {"smiles": "?"}]},
            "invalid_structure",
            "mols[1]",
        ),
    ],
)
def test_errors_name_the_place(service, method, params, kind, where):
    with pytest.raises(ServiceError) as error:
        service.call(method, **params)
    assert (error.value.kind, error.value.where) == (kind, where)


def test_sdf_can_be_read_by_another_program(service):
    records = [
        {
            "mol": {"smiles": "CCO"},
            "name": "ethanol",
            "fields": {"rank": "1", "note": "first line\n\nsecond line"},
        },
        {
            "mol": {"smiles": "c1ccccc1"},
            "name": "two\nlines",
            "fields": {"evil> <name": "$$$$\n>  <fake>\n1"},
        },
    ]
    sdf = service.call("mol.to_sdf", records=records)["sdf"]
    supplier = Chem.SDMolSupplier()
    supplier.SetData(sdf)
    first, second = list(supplier)
    assert (Chem.MolToSmiles(first), first.GetProp("_Name"), first.GetProp("rank")) == ("CCO", "ethanol", "1")
    assert first.GetProp("note") == "first line\n \nsecond line"
    assert first.GetConformer().GetPositions().any()
    assert (Chem.MolToSmiles(second), second.GetProp("_Name")) == ("c1ccccc1", "two lines")
    assert list(second.GetPropNames()) == ["evil name"]


def test_substructure_search(service):
    mols = [{"smiles": s} for s in ("CC(=O)O", "CCO", "OC(=O)CC(=O)O")]
    matches = service.call("mol.substructure", smarts="[CX3](=O)[OX2H]", mols=mols)["matches"]
    assert matches == [[[2, 3, 4]], [], [[2, 3, 1], [5, 6, 7]]]
    limited = service.call("mol.substructure", smarts="[#6]", mols=[{"smiles": "CCCC"}], max_matches=2)[
        "matches"
    ]
    assert limited == [[[1], [2]]]
