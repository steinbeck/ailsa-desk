"""Nitro groups, N-oxides, sulfoxides and their like, written with and without charges: which fragment is in which structure, by RDKit
and without any code of the application.

    python make_charged.py > charged.txt

The search writes these groups without charges (N with five bonds, two of them N=O), people and the drawings of the app write a nitro
group and an N-oxide with charges, and a project may have the charges on its atoms. A fragment is there if one of these ways to write
the structure contains it: N=O of a nitrogen with five bonds may as well be N+ and O- with a single bond, of each nitrogen one. S=O and
P=O are written so by everybody; there the way with charges counts only if the project has the charges.

    structure name element-hydrogens... charges or - bonds...
    typed text # what it means, without charges
    yes / no
"""

from itertools import product

from make_fragments import bonds, pattern, placements
from rdkit import Chem

STRUCTURES = {
    "nitromethane": "C[N+](=O)[O-]", "nitroethane": "CC[N+](=O)[O-]", "nitrobenzene": "c1ccccc1[N+](=O)[O-]",
    "p-dinitrobenzene": "[O-][N+](=O)c1ccc([N+](=O)[O-])cc1", "dinitromethane": "[O-][N+](=O)C[N+](=O)[O-]", "methyl-nitrate": "CO[N+](=O)[O-]",
    "methyl-nitrite": "CON=O", "nitrosomethane": "CN=O", "N-methylhydroxylamine": "CNO", "N,O-dimethylhydroxylamine": "CNOC",
    "acetaldoxime": "CC=NO", "nitrone": "C=[N+](C)[O-]", "trimethylamine-N-oxide": "C[N+](C)(C)[O-]", "trimethylamine": "CN(C)C",
    "pyridine-N-oxide": "c1cc[n+]([O-])cc1", "pyridine": "c1ccncc1", "quinoline-N-oxide": "c1ccc2[n+]([O-])cccc2c1",
    "4-nitropyridine-N-oxide": "c1c[n+]([O-])ccc1[N+](=O)[O-]", "3-nitropyridine": "c1cncc([N+](=O)[O-])c1", "dimethylformamide": "CN(C)C=O",
    "dimethyl-sulfoxide": "C[S+]([O-])C", "dimethyl-sulfone": "C[S+2]([O-])([O-])C", "methyl-methanesulfenate": "CSOC",
    "methyl-methanesulfinate": "C[S+]([O-])OC", "methyl-methanesulfonate": "C[S+2]([O-])([O-])OC", "methylthiomethanol": "CSCO",
    "trimethylphosphine-oxide": "C[P+](C)(C)[O-]", "trimethyl-phosphate": "CO[P+]([O-])(OC)OC", "trimethyl-phosphite": "COP(OC)OC",
    "methyl-nitrophenyl-sulfone": "C[S+2]([O-])([O-])c1ccc([N+](=O)[O-])cc1",
}

# As somebody types it, and what is meant, written by hand.
FRAGMENTS = [
    ("C[N+](=O)[O-]", "C-N(=O)=O"), ("C[N+]([O-])=O", "C-N(=O)=O"), ("[O-][N+](C)=O", "C-N(=O)=O"), ("CN(=O)=O", "C-N(=O)=O"),
    ("[N+](=O)[O-]", "N(=O)=O"), ("N(=O)=O", "N(=O)=O"), ("CN(=O)O", "C-N(=O)-O"), ("O=NO", "O=N-O"), ("ON(=O)=O", "O-N(=O)=O"),
    ("O[N+](=O)[O-]", "O-N(=O)=O"), ("NO", "N-O"), ("N=O", "N=O"), ("N~O", "N~O"), ("CN=O", "C-N=O"), ("CNO", "C-N-O"), ("ONO", "O-N-O"),
    ("C[N+](C)(C)[O-]", "C-N(-C)(-C)=O"), ("CN(C)(C)=O", "C-N(-C)(-C)=O"), ("CN(C)(C)O", "C-N(-C)(-C)-O"), ("CN(C)C", "C-N(-C)-C"),
    ("C=[N+](C)[O-]", "C=N(-C)=O"), ("C=N(C)O", "C=N(-C)-O"), ("C=NO", "C=N-O"), ("CON", "C-O-N"), ("O=N(=O)CN(=O)=O", "O=N(=O)-C-N(=O)=O"),
    ("[O-][N+](=O)CN(=O)=O", "O=N(=O)-C-N(=O)=O"), ("OCN(=O)=O", "O-C-N(=O)=O"),
    ("C[S+]([O-])C", "C-S(=O)-C"), ("CS(=O)C", "C-S(=O)-C"), ("CS(C)O", "C-S(-C)-O"), ("CSO", "C-S-O"), ("SO", "S-O"), ("S=O", "S=O"),
    ("C[S+2]([O-])([O-])C", "C-S(=O)(=O)-C"), ("C[S++]([O-])([O-])C", "C-S(=O)(=O)-C"), ("CS(=O)(=O)C", "C-S(=O)(=O)-C"), ("O=S=O", "O=S=O"),
    ("CS(=O)OC", "C-S(=O)-O-C"), ("C[P+](C)(C)[O-]", "C-P(-C)(-C)=O"), ("CP(C)(C)=O", "C-P(-C)(-C)=O"), ("PO", "P-O"), ("P=O", "P=O"),
    ("OP(O)O", "O-P(-O)-O"), ("CC", "C-C"), ("CN", "C-N"), ("C=O", "C=O"),
]

# With atoms of aromatic rings; RDKit reads these as they stand.
AROMATIC = [
    ("c1ccncc1", "c1ccncc1"), ("c1cc[n+]([O-])cc1", "c1cc[n](=O)cc1"), ("c1ccn(=O)cc1", "c1cc[n](=O)cc1"), ("c1ccccc1", "c1ccccc1"),
    ("c1ccccc1[N+](=O)[O-]", "c1ccccc1-N(=O)=O"), ("c1ccccc1N(=O)O", "c1ccccc1-N(=O)-O"), ("c1ccc2ncccc2c1", "c1ccc2ncccc2c1"),
]


def pairs(mol):
    """Bonds between a positive N, S or P and a negative O."""
    ends = [(b.GetIdx(), b.GetBeginAtom(), b.GetEndAtom()) for b in mol.GetBonds()]
    ends = [(k, a, b) if a.GetFormalCharge() > 0 else (k, b, a) for k, a, b in ends]
    return [(k, a.GetIdx(), b.GetIdx()) for k, a, b in ends if a.GetFormalCharge() > 0 and b.GetFormalCharge() < 0]


def merged(mol, which):
    """The structure with these pairs as double bonds without charges."""
    form = Chem.RWMol(mol)
    for k, plus, minus in which:
        form.GetBondWithIdx(k).SetBondType(Chem.BondType.DOUBLE)
        for i, by in ((plus, -1), (minus, 1)):
            atom = form.GetAtomWithIdx(i)
            atom.SetFormalCharge(atom.GetFormalCharge() + by)
    form = form.GetMol()
    form.UpdatePropertyCache(strict=False)
    Chem.FastFindRings(form)
    return form


def written(mol, charges_in_the_project):
    """Every way to write it that counts."""
    choices = []
    for pair in pairs(mol):
        kept = charges_in_the_project or mol.GetAtomWithIdx(pair[1]).GetSymbol() == "N"
        choices.append([[pair], []] if kept else [[pair]])
    return [merged(mol, sum(choice, [])) for choice in product(*choices)]


def smarts(text):
    """Elements in capitals stand for the element, whether aromatic or not; small letters for atoms of aromatic rings."""
    out = "".join(f"[#{Chem.GetPeriodicTable().GetAtomicNumber(c)}]" if c in "CNOSP" else c for c in text)
    return Chem.MolFromSmarts(out)


def main():
    print("# written by make_charged.py")
    for text, meaning in FRAGMENTS + AROMATIC:
        print("fragment", text, "#", meaning)
    plain = [pattern(meaning) for _, meaning in FRAGMENTS]
    rings = [smarts(meaning) for _, meaning in AROMATIC]
    for name, smiles in STRUCTURES.items():
        flagged = Chem.MolFromSmiles(smiles)
        mol = Chem.Mol(flagged)
        Chem.Kekulize(mol, clearAromaticFlags=True)
        for charged in (False, True) if pairs(mol) else (False,):
            every = [f for w in written(mol, charged) for f in placements(w)]
            hits = "".join("1" if any(f.HasSubstructMatch(p) for f in every) else "0" for p in plain)
            hits += "".join("1" if any(f.HasSubstructMatch(p) for f in written(flagged, charged)) else "0" for p in rings)
            for form in placements(mol if charged else merged(mol, pairs(mol))):
                atoms = ",".join(f"{a.GetSymbol()}{a.GetTotalNumHs()}" for a in mol.GetAtoms())
                charges = ",".join(str(a.GetFormalCharge()) for a in form.GetAtoms())
                print("structure", name, atoms, charges, bonds(form))
                print("contains", hits)


if __name__ == "__main__":
    main()
