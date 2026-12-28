"""Problems with a known answer: structures, their ideal correlations, and variations that use every part of a problem.

    python make_known.py pubchem.csv > known.txt

pubchem.csv holds CID and SMILES of 900 numbers drawn from 1 to 30000 (random.Random(20261228).sample), as PubChem gives
them. The first 130 that qualify are taken in the order drawn: one component, 4 to 20 heavy atoms, elements LSD knows, at
least two carbons with hydrogen. PubChem places no restrictions on the use of these data. The structures in SPECIAL are
common compounds written down for this file, chosen for groups that are rare in the drawn ones.

Only RDKit is used here, nothing of the application, so that the answers are independent of it.
"""

import csv
import sys

from rdkit import Chem, RDLogger

RDLogger.DisableLog("rdApp.*")

# Usual valence, and the others LSD has a symbol for.
VALENCES = {
    "B": (3,), "C": (4,), "N": (3, 5), "O": (2,), "F": (1,), "Si": (4,), "P": (3, 5), "S": (2, 4, 6), "Cl": (1,),
    "Br": (1,), "I": (1,),
}
WANTED = 130

SPECIAL = [
    ("nitrobenzene", "[O-][N+](=O)c1ccccc1"),
    ("nitrobenzene-N5", "O=N(=O)c1ccccc1"),
    ("4-nitrotoluene", "Cc1ccc(cc1)[N+](=O)[O-]"),
    ("nitroethane", "CC[N+](=O)[O-]"),
    ("choline", "C[N+](C)(C)CCO"),
    ("anilinium", "[NH3+]c1ccccc1"),
    ("betaine", "C[N+](C)(C)CC(=O)[O-]"),
    ("pyridine-N-oxide", "[O-][n+]1ccccc1"),
    ("acetate", "CCC(=O)[O-]"),
    ("benzyl-azide", "[N-]=[N+]=NCc1ccccc1"),
    ("dimethyl-sulfoxide-ethyl", "CCS(=O)CC"),
    ("sulfolane", "O=S1(=O)CCCC1"),
    ("tosylamide", "Cc1ccc(cc1)S(N)(=O)=O"),
    ("thiophene-aldehyde", "O=Cc1cccs1"),
    ("triethyl-phosphate", "CCOP(=O)(OCC)OCC"),
    ("triethylphosphine", "CCP(CC)CC"),
    ("phenylboronic-acid", "OB(O)c1ccccc1"),
    ("tetraethylsilane", "CC[Si](CC)(CC)CC"),
    ("1-hexyne", "CCCCC#C"),
    ("2-butyn-1-ol", "CC#CCO"),
    ("3-methyl-1,2-butadiene", "CC(C)=C=C"),
    ("acrylonitrile-methyl", "CC(=C)C#N"),
    ("phenylacetylene", "C#Cc1ccccc1"),
    ("bromo-chloro-fluoropropane", "CC(F)(Cl)CBr"),
    ("iodobenzene", "Ic1ccccc1"),
    ("4-chlorobenzaldehyde", "O=Cc1ccc(Cl)cc1"),
    ("mesitylene", "Cc1cc(C)cc(C)c1"),
    ("durene", "Cc1cc(C)c(C)cc1C"),
    ("adamantane", "C1C2CC3CC1CC(C2)C3"),
    ("cubane-ester", "COC(=O)C12C3C4C1C5C2C3C45"),
    ("norbornadiene", "C1C2C=CC1C=C2"),
    ("p-benzoquinone-methyl", "CC1=CC(=O)C=CC1=O"),
    ("caffeine", "Cn1cnc2c1c(=O)n(C)c(=O)n2C"),
    ("camphor", "CC1(C)C2CCC1(C)C(=O)C2"),
    ("menthol", "CC1CCC(C(C)C)C(O)C1"),
    ("vanillin", "COc1cc(C=O)ccc1O"),
    ("ibuprofen", "CC(C)Cc1ccc(cc1)C(C)C(=O)O"),
    ("spiro-ketone", "O=C1CCC2(CCCC2)C1"),
    ("tert-butyl-methyl-ketone", "CC(=O)C(C)(C)C"),
    ("glutamine", "NC(CCC(N)=O)C(=O)O"),
]


def parse(smiles):
    """A molecule without stereo marks and with fixed double bonds, or None if it does not qualify."""
    mol = Chem.MolFromSmiles(smiles)
    if mol is None or len(Chem.GetMolFrags(mol)) != 1 or not 4 <= mol.GetNumAtoms() <= 20:
        return None
    Chem.RemoveStereochemistry(mol)
    Chem.Kekulize(mol, clearAromaticFlags=True)
    for a in mol.GetAtoms():
        if a.GetSymbol() not in VALENCES or a.GetIsotope() or a.GetNumRadicalElectrons():
            return None
    if sum(a.GetSymbol() == "C" and a.GetTotalNumHs() > 0 for a in mol.GetAtoms()) < 2:
        return None
    return mol


def with_pentavalent_nitrogen(mol):
    """N+ and O- written as N=O, the other way to draw a nitro group. RDKit itself always writes the charges."""
    mol = Chem.RWMol(mol)
    for b in mol.GetBonds():
        n, o = b.GetBeginAtom(), b.GetEndAtom()
        if n.GetFormalCharge() == -o.GetFormalCharge() != 0:
            for a in (n, o):
                a.SetFormalCharge(0)
                a.SetNoImplicit(True)
            b.SetBondType(Chem.BondType.DOUBLE)
    mol = mol.GetMol()
    mol.UpdatePropertyCache(strict=False)
    return mol


def order(bond):
    return int(bond.GetBondTypeAsDouble())


def describe(mol):
    """Per atom: element, charge, valence if it is not the usual one, hybridisation, hydrogens."""
    atoms = []
    for a in mol.GetAtoms():
        used = sum(order(b) for b in a.GetBonds()) + a.GetTotalNumHs()
        element, charge = a.GetSymbol(), a.GetFormalCharge()
        # The valence of the neutral element: N+ with four bonds is N(III), O- with one is O(II).
        shift = {"N": charge, "P": charge, "O": charge, "S": charge, "B": -charge}.get(element, -abs(charge))
        valence = used - shift
        if valence not in VALENCES[element]:
            return None
        pi = sum(order(b) - 1 for b in a.GetBonds())
        atoms.append({
            "element": element, "charge": charge, "valence": None if valence == VALENCES[element][0] else valence,
            "hybrid": [max(1, 3 - pi)], "hydrogens": [a.GetTotalNumHs()],
        })
    return atoms


def orbits(mol):
    """Atoms that symmetry exchanges have the same number."""
    # Double bonds must not break the symmetry of a benzene ring.
    flat = Chem.RWMol(mol)
    for b in flat.GetBonds():
        b.SetBondType(Chem.BondType.SINGLE)
    for a in flat.GetAtoms():
        a.SetNoImplicit(True)
        a.SetNumExplicitHs(0)
        a.SetAtomMapNum(0)
        # Hydrogens and charge as an artificial isotope: the comparison looks at element, isotope and bonds.
        a.SetIsotope(1 + 10 * mol.GetAtomWithIdx(a.GetIdx()).GetTotalNumHs() + a.GetFormalCharge() + 1)
        a.SetFormalCharge(0)
    flat = flat.GetMol()
    flat.UpdatePropertyCache(strict=False)
    number = list(range(mol.GetNumAtoms()))
    for image in flat.GetSubstructMatches(flat, uniquify=False, maxMatches=200000):
        for i, j in enumerate(image):
            low = min(number[i], number[j])
            old = {number[i], number[j]}
            number = [low if n in old else n for n in number]
    return number


def correlations(mol, atoms, orbit, exchangeable):
    """HMBC over two and three bonds, COSY over three; one entry for each pair of signals."""
    far = Chem.GetDistanceMatrix(mol)
    n = len(atoms)
    members = {o: [i for i in range(n) if orbit[i] == o] for o in set(orbit)}
    carbon = [atoms[i]["element"] == "C" for i in range(n)]
    proton = [atoms[i]["hydrogens"][0] > 0 and (carbon[i] or exchangeable) for i in range(n)]
    links = []
    for p in sorted(members):
        for q in sorted(members):
            a, b = members[p], members[q]
            apart = {int(far[i][j]) for i in a for j in b if i != j}
            if carbon[p] and proton[q] and apart & {1, 2}:
                links.append(["hmbc", a, b, None])
            if p <= q and proton[p] and proton[q] and 1 in apart:
                links.append(["cosy", a, b, None])
    return links


def case(name, smiles, mol, style):
    atoms = describe(mol)
    if atoms is None:
        return None
    n = len(atoms)
    orbit = orbits(mol)
    far = Chem.GetDistanceMatrix(mol)
    truth = ([a["hydrogens"][0] for a in atoms], sorted(
        (min(b.GetBeginAtomIdx(), b.GetEndAtomIdx()), max(b.GetBeginAtomIdx(), b.GetEndAtomIdx()), order(b))
        for b in mol.GetBonds()))
    links = correlations(mol, atoms, orbit, style in ("exchangeable", "tolerance"))
    extra = []
    single = [o for o in range(n) if orbit.count(orbit[o]) == 1]
    carbons = [i for i in single if atoms[i]["element"] == "C"]
    protons = [i for i in carbons if atoms[i]["hydrogens"][0] > 0]
    long = [(a, b) for a in carbons for b in protons if a != b and far[a][b] == 3]
    if style == "thinned":
        # Two of three correlations, as in a real spectrum.
        links = [l for k, l in enumerate(links) if k % 3 != 2]
    elif style == "far" and long:
        links.append(["hmbc", [long[0][0]], [long[0][1]], (2, 4)])
    elif style == "tolerance" and long:
        links.append(["hmbc", [long[-1][0]], [long[-1][1]], None])
        extra.append("tolerance 1 4")
    elif style == "either" and len(protons) > 2:
        # Two protons at the same shift: whatever one of them shows may belong to the other.
        x, y = protons[0], protons[-1]
        links = [[k, a, sorted({x, y}) if b in ([x], [y]) else b, r] for k, a, b, r in links]
        links = [l for k, l in enumerate(links) if l not in links[:k] and not set(l[1]) & set(l[2])]
    elif style == "open":
        # As if DEPT were missing for two carbons.
        for i in protons[:2]:
            h = atoms[i]["hydrogens"][0]
            atoms[i]["hydrogens"] = sorted({h, h + 1 if h < 3 else h - 1, max(h - 1, 0)})
            atoms[i]["hybrid"] = sorted({atoms[i]["hybrid"][0], 2, 3})
    elif style == "rules":
        neighbours = {i: [b.GetOtherAtomIdx(i) for b in mol.GetAtomWithIdx(i).GetBonds()] for i in range(n)}
        for i in carbons[:3]:
            of = [atoms[j] for j in neighbours[i]]
            extra.append(f"rule exactly {sum(a['element'] == 'C' for a in of)} {i} element C")
            extra.append(f"rule atleast {sum(a['hybrid'] == [2] for a in of)} {i} hybrid 2")
            extra.append(f"rule atmost {sum(a['element'] == 'C' and a['hydrogens'] == [2] for a in of)} {i} carbon 2")
        cycles = {len(r) for r in all_cycles(mol)}
        extra += [f"ring {size}" for size in (3, 4) if size not in cycles]
        b = max(mol.GetBonds(), key=lambda b: (order(b), -b.GetIdx()))
        x, y = b.GetBeginAtomIdx(), b.GetEndAtomIdx()
        kind = [f"{atoms[i]['element']}:{atoms[i]['hybrid'][0]}:{atoms[i]['hydrogens'][0]}" for i in (x, y)]
        extra.append(f"fragment required {kind[0]} {kind[1]} 0-1:{order(b)}")
        if not mol.HasSubstructMatch(Chem.MolFromSmarts("O-O")):
            extra.append("fragment forbidden O:-:- O:-:- 0-1:1")
    lines = [f"case {name} {style} {smiles}"]
    for i, a in enumerate(atoms):
        named = a["element"] == "C" or any(i in l[1] + l[2] for l in links)
        shared = orbit.count(orbit[i]) > 1 and named
        lines.append("atom {} {} {} {} {} {} {}".format(
            a["element"], a["valence"] or "-", a["charge"], ",".join(map(str, a["hybrid"])),
            ",".join(map(str, a["hydrogens"])), i + 1 if named else "-", orbit[i] if shared else "-"))
    lines.append(f"hydrogens {sum(truth[0])}")
    for kind, a, b, reach in links:
        lines.append(" ".join([kind, ",".join(map(str, a)), ",".join(map(str, b))] + [str(r) for r in reach or ()]))
    lines += extra
    lines.append("truth {} {}".format(",".join(map(str, truth[0])), " ".join(f"{a}-{b}:{o}" for a, b, o in truth[1])))
    return "\n".join(lines) + "\n"


def all_cycles(mol):
    """Every closed path of up to six atoms, as sets of atoms."""
    near = {a.GetIdx(): [x.GetIdx() for x in a.GetNeighbors()] for a in mol.GetAtoms()}
    found = set()

    def walk(path):
        for to in near[path[-1]]:
            if to == path[0] and len(path) > 2:
                found.add(frozenset(path))
            elif to > path[0] and to not in path and len(path) < 6:
                walk(path + [to])

    for start in near:
        walk([start])
    return found


STYLES = ["exchangeable", "far", "tolerance", "either", "open", "rules", "thinned"]


def main():
    drawn = []
    with open(sys.argv[1], newline="") as file:
        for row in csv.DictReader(file):
            mol = parse(row["SMILES"]) if len(drawn) < WANTED else None
            if mol is not None and describe(mol) is not None:
                drawn.append((row["CID"], Chem.MolToSmiles(mol), mol))
    special = []
    for name, smiles in SPECIAL:
        mol = parse(smiles)
        if name.endswith("-N5"):
            mol = with_pentavalent_nitrogen(mol)
        assert mol is not None and describe(mol) is not None, name
        special.append((name, smiles if name.endswith("-N5") else Chem.MolToSmiles(mol), mol))
    for k, (name, smiles, mol) in enumerate(special + drawn):
        for style in ["plain", STYLES[k % len(STYLES)]]:
            sys.stdout.write(case(name, smiles, mol, style))


if __name__ == "__main__":
    main()
