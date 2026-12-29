"""Which structures contain which fragment, by RDKit and without any code of the application.

    python make_fragments.py > fragments.txt

A fragment states bond orders. Whether a structure with alternating double bonds contains it must not depend on where the drawing has
them, but one drawing has to contain the fragment as a whole: benzene has single bonds and double bonds, and no drawing of it has
six single bonds. This script lists every placement of the double bonds; the fragment is there if RDKit finds it in one of them.

    structure name element-hydrogens... bonds...
    fragment elements... bonds...
    yes / no
"""

from rdkit import Chem, RDLogger

RDLogger.DisableLog("rdApp.*")

STRUCTURES = {
    "benzene": "c1ccccc1", "toluene": "Cc1ccccc1", "styrene": "C=Cc1ccccc1", "biphenyl": "c1ccccc1-c1ccccc1",
    "naphthalene": "c1ccc2ccccc2c1", "phenanthrene": "c1ccc2c(c1)ccc1ccccc12", "azulene": "c1ccc2cccc2cc1", "indene": "C1C=Cc2ccccc12",
    "tetralin": "C1CCc2ccccc2C1", "cyclooctatetraene": "C1=CC=CC=CC=C1", "cyclobutadiene": "C1=CC=C1", "pentalene": "C1=CC2=CC=CC2=C1",
    "fulvene": "C=C1C=CC=C1", "heptafulvene": "C=C1C=CC=CC=C1", "o-xylylene": "C=C1C=CC=CC1=C", "p-xylylene": "C=C1C=CC(=C)C=C1",
    "cyclohexane": "C1CCCCC1", "cyclohexene": "C1CCC=CC1", "cyclohexa-1,3-diene": "C1CC=CC=C1", "cyclohexa-1,4-diene": "C1C=CCC=C1",
    "hexatriene": "C=CC=CC=C", "butadiene": "C=CC=C", "isobutane": "CC(C)C", "isobutene": "CC(C)=C", "allene": "C=C=C",
    "butatriene": "C=C=C=C", "vinylacetylene": "C=CC#C", "diacetylene": "C#CC#C", "phenylacetylene": "C#Cc1ccccc1", "2-butyne": "CC#CC",
    "phenol": "Oc1ccccc1", "benzaldehyde": "O=Cc1ccccc1", "p-benzoquinone": "O=C1C=CC(=O)C=C1", "o-benzoquinone": "O=C1C=CC=CC1=O",
    "acetophenone": "CC(=O)c1ccccc1", "furan": "c1ccoc1", "benzofuran": "c1ccc2occc2c1", "isobenzofuran": "c1ccc2cocc2c1",
    "2-pyridone": "O=c1cccc[nH]1", "pyridine": "c1ccncc1", "pyrazine": "c1cnccn1", "quinoline": "c1ccc2ncccc2c1", "indole": "c1ccc2[nH]ccc2c1",
    "imidazole": "c1c[nH]cn1", "thiophene": "c1ccsc1", "4-pyranone": "O=c1ccocc1", "coumarin": "O=c1ccc2ccccc2o1", "acetic acid": "CC(=O)O",
    "cyclohexenone": "O=C1CCCC=C1", "mesitylene": "Cc1cc(C)cc(C)c1", "norbornadiene": "C1C2C=CC1C=C2", "triphenylene": "c1ccc2c(c1)c1ccccc1c1ccccc21",
}

FRAGMENTS = [
    "C-C", "C=C", "C#C", "C-C-C", "C-C(-C)-C", "C-C(-C)(-C)-C", "C=C(-C)-C", "C-C=C", "C=C-C=C", "C=C=C", "C-C=C-C", "C=C-C-C=C", "C=C-C=C-C=C",
    "C=C-C=C-C=C-C=C", "C-C=C-C=C-C=C-C", "C1-C-C-C-C-C1", "C1=C-C-C-C-C1", "C1=C-C=C-C-C1", "C1=C-C-C=C-C1", "C1=C-C=C-C=C1", "C1-C-C-C-C1", "C1=C-C-C-C1",
    "C1=C-C=C-C1", "C1-C-C-C1", "C1=C-C=C1", "C1-C-C-C-C-C-C-C1", "C1=C-C=C-C=C-C=C1", "C1-C-C-C-C-C-C1", "C1=C-C=C-C=C-C1", "C=C1-C=C-C=C-C1=C", "C=C1-C=C-C(=C)-C=C1",
    "C-O", "C=O", "C-C(=O)-C", "O-C=C", "C=C-O-C=C", "O-C=C-C=C", "O=C-C=C", "C1-C-C-O-C1", "C1=C-C-O-C1", "C1=C-O-C=C1", "C1=C-C=C-O1", "C-C#C", "C=C-C#C",
    "N=C", "N-C", "C=N-C=C", "N=C-C=C", "N-C=N", "C1-C-C-N-C-C1", "C1=C-C=N-C=C1", "C1=C-N=C-C=N1", "O=C-N", "C-S", "C=C-S-C=C", "C1=C-C=C2-C(=C1)-C=C-C=C2",
    "C1-C-C-C2-C-C-C-C-C2-C1", "C1=C-C2=C-C=C-C=C2-C=C1", "C=C-C(=C)-C=C",
]


def forms(smiles):
    mol = Chem.MolFromSmiles(smiles)
    Chem.Kekulize(mol, clearAromaticFlags=True)
    return placements(mol)


def placements(mol):
    """Every placement of the double bonds that leaves each atom as many as it has, as molecules without any mark for aromatic."""
    pairs = [(b.GetBeginAtomIdx(), b.GetEndAtomIdx()) for b in mol.GetBonds()]
    left = [0] * mol.GetNumAtoms()
    for b in mol.GetBonds():
        for i in (b.GetBeginAtomIdx(), b.GetEndAtomIdx()):
            left[i] += int(b.GetBondTypeAsDouble()) - 1
    found = []

    def go(k, extra):
        if k == len(pairs):
            if not any(left):
                found.append(list(extra))
            return
        a, b = pairs[k]
        for more in range(min(left[a], left[b]) + 1):
            left[a] -= more
            left[b] -= more
            # An atom whose bonds are all placed must have nothing left.
            if all(left[i] == 0 or any(i in p for p in pairs[k + 1 :]) for i in (a, b)):
                go(k + 1, [*extra, more])
            left[a] += more
            left[b] += more

    go(0, [])
    listed = []
    for extra in found:
        form = Chem.RWMol(mol)
        for bond, more in zip(form.GetBonds(), extra):
            bond.SetBondType(Chem.BondType.values[1 + more])
        listed.append(form.GetMol())
    return listed


# Known from any textbook.
COUNTS = {"benzene": 2, "naphthalene": 3, "phenanthrene": 5, "triphenylene": 9, "azulene": 2, "cyclooctatetraene": 2, "biphenyl": 4, "furan": 1}


def pattern(text):
    """`C-C` as SMARTS: any carbon, exactly this bond."""
    out = "".join(f"[#{Chem.GetPeriodicTable().GetAtomicNumber(c)}]" if c.isalpha() else c for c in text)
    return Chem.MolFromSmarts(out)


def bonds(mol):
    kinds = {Chem.BondType.SINGLE: 1, Chem.BondType.DOUBLE: 2, Chem.BondType.TRIPLE: 3}
    return " ".join(f"{b.GetBeginAtomIdx()}-{b.GetEndAtomIdx()}:{kinds[b.GetBondType()]}" for b in mol.GetBonds())


def main():
    print("# written by make_fragments.py")
    patterns = [pattern(f) for f in FRAGMENTS]
    for text, p in zip(FRAGMENTS, patterns):
        print("fragment", ",".join(Chem.GetPeriodicTable().GetElementSymbol(a.GetAtomicNum()) for a in p.GetAtoms()), bonds(p), f"# {text}")
    for name, smiles in STRUCTURES.items():
        every = forms(smiles)
        assert len(every) == COUNTS.get(name, len(every)), f"{name}: {len(every)} placements"
        hits = "".join("1" if any(f.HasSubstructMatch(p) for f in every) else "0" for p in patterns)
        # Each drawing is asked on its own: the answer has to be the same for all of them.
        for form in every:
            atoms = ",".join(f"{a.GetSymbol()}{a.GetTotalNumHs()}" for a in form.GetAtoms())
            print("structure", name.replace(" ", "-"), atoms, bonds(form))
            print("contains", hits)


if __name__ == "__main__":
    main()
