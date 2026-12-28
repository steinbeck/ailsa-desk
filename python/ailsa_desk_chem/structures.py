"""Structures on the wire: reading them, describing them, 2D coordinates, SDF and substructure search."""

from __future__ import annotations

from dataclasses import dataclass

from rdkit import Chem, RDLogger
from rdkit.Chem import rdDepictor, rdinchi
from rdkit.Chem.rdMolDescriptors import CalcMolFormula

from .errors import INVALID_SMARTS, INVALID_STRUCTURE, RpcError, invalid_params

# Failures are reported as errors to the client; RDKit's own log lines would only repeat them.
RDLogger.DisableLog("rdApp.*")

MAX_ATOMS = 999
_ID = "_ailsa_id"
_ORDERS = {1: Chem.BondType.SINGLE, 2: Chem.BondType.DOUBLE, 3: Chem.BondType.TRIPLE}
_ORDER_OF = {bond_type: order for order, bond_type in _ORDERS.items()}
_IMIDIC_ACID = Chem.MolFromSmarts("[OX2H1]-[CX3]=[NX2]")
_WEDGES = {Chem.BondDir.BEGINWEDGE: "up", Chem.BondDir.BEGINDASH: "down"}


@dataclass
class Structure:
    """A sanitised RDKit molecule without explicit hydrogens, and the client's number of each atom."""

    mol: Chem.Mol
    ids: list[int]

    @property
    def smiles(self) -> str:
        return Chem.MolToSmiles(self.mol)

    def smiles_order(self) -> tuple[str, list[int]]:
        """Canonical SMILES and the atom ids in the order in which the SMILES lists them."""
        smiles = Chem.MolToSmiles(self.mol)
        order = self.mol.GetPropsAsDict(True, True)["_smilesAtomOutputOrder"]
        return smiles, [self.ids[i] for i in order]


# ---------------------------------------------------------------------------------------- reading


def read(value, where: str = "mol") -> Structure:
    """Structure from ``{"smiles": …}``, ``{"molblock": …}``, ``{"atoms": …, "bonds": …}`` or ``{"inchi": …}``.

    A description returned by this service carries several of these; the molblock wins because it is
    the only complete one, but the atom ids are taken from ``atoms``.
    """
    if not isinstance(value, dict):
        raise invalid_params("a structure must be an object", where)
    if isinstance(value.get("molblock"), str):
        structure = from_molblock(value["molblock"], where)
        if "atoms" in value:
            ids = [
                _integer(a, "id", f"{where}.atoms[{i}]") for i, a in enumerate(_array(value, "atoms", where))
            ]
            if len(ids) != len(structure.ids) or len(set(ids)) != len(ids):
                raise invalid_params("atoms and molblock do not describe the same atoms", where)
            structure.ids = ids
        return structure
    if "atoms" in value:
        return from_graph(value, where)
    if isinstance(value.get("smiles"), str):
        return from_smiles(value["smiles"], where)
    if isinstance(value.get("inchi"), str):
        return from_inchi(value["inchi"], where)
    raise invalid_params("a structure needs smiles, molblock, inchi, or atoms and bonds", where)


def from_smiles(smiles: str, where: str = "smiles") -> Structure:
    mol = Chem.MolFromSmiles(smiles, sanitize=False) if smiles.strip() else None
    if mol is None:
        raise RpcError(INVALID_STRUCTURE, "the SMILES cannot be read", where)
    return _finish(mol, where)


def from_inchi(inchi: str, where: str = "inchi") -> Structure:
    """Structure from an InChI, with amides as amides.

    A standard InChI does not say which of several atoms carries a mobile hydrogen, and the InChI library
    then usually puts it on oxygen: acetamide becomes CC(=N)O. Such groups are turned back into the common
    form, which has the same InChI.
    """
    mol = rdinchi.InchiToMol(inchi.strip(), False, False)[0]
    if mol is None or not mol.GetNumAtoms():
        raise RpcError(INVALID_STRUCTURE, "the InChI cannot be read", where)
    structure = _finish(mol, where)
    rw = Chem.RWMol(structure.mol)
    for oxygen, carbon, nitrogen in rw.GetSubstructMatches(_IMIDIC_ACID):
        double = rw.GetBondBetweenAtoms(carbon, nitrogen)
        if double.GetBondType() != Chem.BondType.DOUBLE:
            continue  # the carbon already gave its double bond to another nitrogen's group
        double.SetStereo(Chem.BondStereo.STEREONONE)
        double.SetBondType(Chem.BondType.SINGLE)
        rw.GetBondBetweenAtoms(oxygen, carbon).SetBondType(Chem.BondType.DOUBLE)
        for index, change in ((oxygen, -1), (nitrogen, 1)):
            atom = rw.GetAtomWithIdx(index)
            hydrogens = atom.GetTotalNumHs() + change
            atom.SetNoImplicit(True)
            atom.SetNumExplicitHs(hydrogens)
    for atom, number in zip(rw.GetAtoms(), structure.ids, strict=True):
        atom.SetIntProp(_ID, number)
    return _finish(rw.GetMol(), where)


def from_molblock(molblock: str, where: str = "molblock") -> Structure:
    try:
        mol = Chem.MolFromMolBlock(molblock, sanitize=False, removeHs=False)
    except Exception:  # RDKit raises various C++ exceptions for broken V3000 blocks
        mol = None
    if mol is None or not mol.GetNumAtoms():
        raise RpcError(INVALID_STRUCTURE, "the molblock cannot be read or has no atoms", where)
    return _finish(mol, where)


def from_graph(value: dict, where: str = "mol") -> Structure:
    """Structure from atoms with explicit hydrogen counts; nothing is inferred from valences."""
    rw = Chem.RWMol()
    index: dict[int, int] = {}
    for i, atom in enumerate(_array(value, "atoms", where)):
        at = f"{where}.atoms[{i}]"
        number = _integer(atom, "id", at)
        if number in index:
            raise invalid_params(f"atom id {number} occurs twice", at)
        element = atom.get("element")
        try:
            new = Chem.Atom(element)
        except Exception as exc:
            raise invalid_params(f"unknown element {element!r}", at) from exc
        new.SetNoImplicit(True)
        new.SetNumExplicitHs(_integer(atom, "h", at, low=0, high=4))
        new.SetFormalCharge(_integer(atom, "charge", at, default=0, low=-4, high=4))
        new.SetIntProp(_ID, number)
        index[number] = rw.AddAtom(new)
    if not index:
        raise invalid_params("a structure needs at least one atom", where)
    for i, bond in enumerate(_array(value, "bonds", where)):
        at = f"{where}.bonds[{i}]"
        a, b = _integer(bond, "a", at), _integer(bond, "b", at)
        order = _integer(bond, "order", at)
        if a not in index or b not in index or a == b or order not in _ORDERS:
            raise invalid_params("a bond needs two different atom ids and the order 1, 2 or 3", at)
        if rw.GetBondBetweenAtoms(index[a], index[b]) is not None:
            raise invalid_params(f"atoms {a} and {b} are bonded twice", at)
        rw.AddBond(index[a], index[b], _ORDERS[order])
    return _finish(rw.GetMol(), where)


def _finish(mol: Chem.Mol, where: str) -> Structure:
    """Sanitise, fold explicit hydrogens into counts and collect the atom ids."""
    if mol.GetNumAtoms() > MAX_ATOMS:
        raise RpcError(INVALID_STRUCTURE, f"the structure has more than {MAX_ATOMS} atoms", where)
    for atom in mol.GetAtoms():
        if not atom.HasProp(_ID):
            atom.SetIntProp(_ID, atom.GetIdx() + 1)
    try:
        Chem.SanitizeMol(mol)
        Chem.AssignStereochemistry(mol, cleanIt=True, force=True)
        mol = Chem.RemoveHs(mol)
    except Exception as exc:  # RDKit's sanitisation errors do not share a base class
        raise RpcError(INVALID_STRUCTURE, str(exc).strip().split("\n")[0], where) from exc
    ids = []
    for atom in mol.GetAtoms():
        ids.append(atom.GetIntProp(_ID))
        atom.ClearProp(_ID)
    return Structure(mol, ids)


def _array(value: dict, key: str, where: str) -> list[dict]:
    items = value.get(key)
    if not isinstance(items, list) or not all(isinstance(x, dict) for x in items):
        raise invalid_params(f"{key} must be an array of objects", where)
    return items


def _integer(value: dict, key: str, where: str, default=None, low=None, high=None) -> int:
    number = value.get(key, default)
    if type(number) is not int or (low is not None and number < low) or (high is not None and number > high):
        limits = "" if low is None else f" from {low} to {high}"
        raise invalid_params(f"{key} must be an integer{limits}", where)
    return number


# ------------------------------------------------------------------------------------- describing


def graph(structure: Structure) -> dict:
    """Atoms and bonds in the form that ``read`` accepts, with Kekulé bond orders."""
    kekule = Chem.Mol(structure.mol)
    Chem.Kekulize(kekule)
    ids = structure.ids
    return {
        "atoms": [
            {
                "id": ids[a.GetIdx()],
                "element": a.GetSymbol(),
                "h": a.GetTotalNumHs(),
                "charge": a.GetFormalCharge(),
            }
            for a in kekule.GetAtoms()
        ],
        "bonds": [
            {
                "a": ids[b.GetBeginAtomIdx()],
                "b": ids[b.GetEndAtomIdx()],
                # Dative and other special bonds are drawn and counted as single bonds.
                "order": _ORDER_OF.get(b.GetBondType(), 1),
            }
            for b in kekule.GetBonds()
        ],
    }


def describe(structure: Structure, new_layout: bool = False) -> dict:
    """Everything a client needs to show and identify a structure.

    2D coordinates that came with the structure are kept unless ``new_layout`` is set.
    """
    mol = Chem.Mol(structure.mol)
    if new_layout or not _has_2d(mol):
        rdDepictor.Compute2DCoords(mol, canonOrient=True, useRingTemplates=True)
        rdDepictor.StraightenDepiction(mol)
    Chem.WedgeMolBonds(mol, mol.GetConformer())
    result = graph(Structure(mol, structure.ids))

    ranks = list(Chem.CanonicalRankAtoms(mol, breakTies=False, includeChirality=False))
    first: dict[int, int] = {}
    for rank, number in zip(ranks, structure.ids, strict=True):
        first.setdefault(rank, number)
    positions = mol.GetConformer().GetPositions()
    for atom, rank, entry, (x, y, _z) in zip(mol.GetAtoms(), ranks, result["atoms"], positions, strict=True):
        entry["aromatic"] = atom.GetIsAromatic()
        entry["symmetry"] = first[rank]
        entry["x"], entry["y"] = round(float(x), 4), round(float(y), 4)
    for bond, entry in zip(mol.GetBonds(), result["bonds"], strict=True):
        entry["aromatic"] = bond.GetIsAromatic()
        entry["wedge"] = _WEDGES.get(bond.GetBondDir())

    inchi = rdinchi.MolToInchi(structure.mol)[0]
    result["smiles"] = structure.smiles
    result["inchi"] = inchi or None
    result["inchikey"] = rdinchi.InchiToInchiKey(inchi) if inchi else None
    result["formula"] = CalcMolFormula(mol)
    result["molblock"] = Chem.MolToMolBlock(mol)
    return result


def _has_2d(mol: Chem.Mol) -> bool:
    if not mol.GetNumConformers():
        return False
    conformer = mol.GetConformer()
    if conformer.Is3D():
        return False
    spread = conformer.GetPositions()[:, :2]
    return mol.GetNumAtoms() == 1 or bool((spread.max(axis=0) > spread.min(axis=0)).any())


def inchikey(structure: Structure) -> str | None:
    inchi = rdinchi.MolToInchi(structure.mol)[0]
    return rdinchi.InchiToInchiKey(inchi) if inchi else None


# ---------------------------------------------------------------------------- SDF and substructures


def to_sdf(items: list[tuple[Structure, str, dict[str, str]]]) -> str:
    """SD file text; each item is a structure with its title and data fields."""
    records = []
    for structure, name, properties in items:
        mol = structure.mol
        if not _has_2d(mol):
            mol = Chem.Mol(mol)
            rdDepictor.Compute2DCoords(mol, canonOrient=True, useRingTemplates=True)
        # The title is the first line of the molblock; more than one line would shift the header.
        title = " ".join(name.split())[:80]
        block = Chem.MolToMolBlock(mol)
        fields = "".join(f">  <{_field_name(k)}>\n{_field_value(v)}\n\n" for k, v in properties.items())
        records.append(title + "\n" + block.split("\n", 1)[1] + fields + "$$$$\n")
    return "".join(records)


def _field_name(name: str) -> str:
    return "".join(c for c in " ".join(name.split()) if c not in "<>")


def _field_value(value: str) -> str:
    # A blank line ends a data field and $$$$ ends the record, so neither may occur inside a value.
    lines = value.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    return "\n".join(" " + x if not x.strip() or x.startswith(("$$$$", ">")) else x for x in lines)


def compile_smarts(smarts: str) -> Chem.Mol:
    query = Chem.MolFromSmarts(smarts) if smarts.strip() else None
    if query is None:
        raise RpcError(INVALID_SMARTS, "the SMARTS pattern cannot be read", "smarts")
    return query


def matches(structure: Structure, query: Chem.Mol, limit: int) -> list[list[int]]:
    """Atom ids of every distinct match, in the order of the query atoms."""
    found = structure.mol.GetSubstructMatches(query, uniquify=True, maxMatches=limit)
    return [[structure.ids[i] for i in match] for match in found]
