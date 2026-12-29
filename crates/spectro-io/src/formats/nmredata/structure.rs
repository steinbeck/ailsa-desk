//! The structure in an NMReDATA file: a molfile (CTfile V2000 or V3000).

use crate::error::{Error, ErrorKind, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write;

/// Atoms and bonds as they stand in the file. Hydrogens may be atoms of their own or only be counted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    /// First line of the molfile, often the name of the compound. Text from outside.
    pub title: String,
    /// The coordinates are a model in space (in ångström) and not a drawing.
    pub spatial: bool,
    /// The wedges state the absolute configuration (chiral flag of the molfile).
    pub chiral: bool,
    pub atoms: Vec<Atom>,
    pub bonds: Vec<Bond>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Atom {
    /// Element symbol; deuterium and tritium are `H` with an isotope. Query atoms such as `A` or `R#` stay as written.
    pub element: String,
    pub position: [f64; 3],
    pub charge: i8,
    /// Mass number, if the file names an isotope.
    pub isotope: Option<u16>,
    /// Unpaired electrons.
    pub unpaired: u8,
    /// Hydrogens that are not atoms of their own, by the usual valences.
    pub hydrogens: u8,
    /// Name of the atom in the drawing.
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bond {
    /// Indices into [`Structure::atoms`], from 0. A wedge starts at `a`.
    pub a: usize,
    pub b: usize,
    /// 1, 2, 3, or 4 for aromatic.
    pub order: u8,
    pub drawn: Drawn,
}

/// How a bond is drawn to show the configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Drawn {
    #[default]
    Plain,
    Up,
    Down,
    /// Wavy: the configuration is unknown.
    Either,
    /// A double bond drawn crossed: cis or trans is unknown.
    Crossed,
}

/// Atoms and bonds a molfile of the old kind can state, as three-digit numbers.
const MOST_V2000: usize = 999;

/// Larger structures are not cases for this program.
const MOST_ATOMS: usize = 5_000;
const MOST_BONDS: usize = 10_000;

impl Structure {
    /// The atoms bound to each atom.
    pub fn neighbours(&self) -> Vec<Vec<usize>> {
        let mut near = vec![Vec::new(); self.atoms.len()];
        for bond in &self.bonds {
            for (from, to) in [(bond.a, bond.b), (bond.b, bond.a)] {
                if let Some(list) = near.get_mut(from) {
                    list.push(to);
                }
            }
        }
        near
    }

    pub(super) fn is_hydrogen(&self, atom: usize) -> bool {
        self.atoms.get(atom).is_some_and(|a| a.element == "H")
    }

    /// Number of all hydrogens at an atom, drawn or counted.
    pub fn hydrogens_at(&self, atom: usize) -> usize {
        let counted = self.atoms.get(atom).map_or(0, |a| usize::from(a.hydrogens));
        let ends = self.bonds.iter().filter_map(|b| match atom {
            x if x == b.a => Some(b.b),
            x if x == b.b => Some(b.a),
            _ => None,
        });
        counted + ends.filter(|&other| self.is_hydrogen(other)).count()
    }
}

/// Reads one molfile. `remarks` collects what was repaired or guessed.
pub(super) fn read(path: &str, lines: &[&str], remarks: &mut Vec<String>) -> Result<Structure> {
    // Some programs leave out a line of the header; the version at the end of the counts line tells where it is.
    let versions = ["V2000", "V3000"];
    let counts = lines.iter().take(8).position(|l| versions.iter().any(|v| l.trim_end().ends_with(v))).unwrap_or(3);
    let Some(line) = lines.get(counts) else {
        return Err(Error::malformed(path, "the file has no structure: the molfile ends within its header"));
    };
    if counts != 3 {
        remarks.push(format!("The header of the structure has {counts} lines instead of 3."));
    }
    let title = if counts >= 3 { lines.get(counts - 3).map_or("", |l| l.trim()) } else { "" };
    let spatial = counts >= 2 && lines.get(counts - 2).and_then(|l| l.get(20..22)) == Some("3D");
    let rest = lines.get(counts + 1..).unwrap_or(&[]);
    let mut structure = if line.trim_end().ends_with("V3000") {
        read_v3000(path, rest, remarks)?
    } else {
        read_v2000(path, line, rest, remarks)?
    };
    structure.title = title.to_owned();
    structure.spatial = spatial || structure.atoms.iter().any(|a| a.position[2].abs() > 1e-6);
    if structure.atoms.len() > 1 && structure.atoms.windows(2).all(|w| w[0].position == w[1].position) {
        remarks.push("All atoms of the structure lie at the same point; the file holds no drawing of it.".to_owned());
    }
    Ok(structure)
}

/// What the properties of an atom say before hydrogens are counted.
#[derive(Default, Clone)]
struct Extra {
    /// Stated valence.
    valence: Option<u8>,
    /// 1 singlet, 2 doublet, 3 triplet.
    radical: u8,
}

fn read_v2000(path: &str, counts: &str, lines: &[&str], remarks: &mut Vec<String>) -> Result<Structure> {
    let bad = |what: String| Error::malformed(path, what);
    let fields: Vec<&str> = counts.split_whitespace().collect();
    let number = |from: usize, field: usize| -> Option<usize> {
        let fixed = counts.get(from..from + 3).and_then(|t| t.trim().parse().ok());
        fixed.or_else(|| fields.get(field)?.parse().ok())
    };
    let (Some(atoms), Some(bonds)) = (number(0, 0), number(3, 1)) else {
        return Err(bad("the file has no structure: the numbers of atoms and bonds are missing".to_owned()));
    };
    if atoms > MOST_ATOMS || bonds > MOST_BONDS {
        return Err(Error::new(ErrorKind::TooLarge, path, format!("a structure with {atoms} atoms is not read")));
    }
    if atoms + bonds > lines.len() {
        return Err(bad(format!("the structure is cut off: {atoms} atoms and {bonds} bonds are announced")));
    }
    let (atom_lines, rest) = lines.split_at(atoms);
    let (bond_lines, rest) = rest.split_at(bonds);

    let mut structure = Structure { chiral: number(12, 4) == Some(1), ..Structure::default() };
    let mut extras = Vec::with_capacity(atoms);
    for (i, line) in atom_lines.iter().enumerate() {
        let (atom, extra) =
            atom_line(line).ok_or_else(|| bad(format!("the line of atom {} cannot be understood", i + 1)))?;
        structure.atoms.push(atom);
        extras.push(extra);
    }
    for (i, line) in bond_lines.iter().enumerate() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let fixed = |n: usize| line.get(n * 3..n * 3 + 3).and_then(|t| t.trim().parse::<usize>().ok());
        let loose = |n: usize| fields.get(n).and_then(|t| t.parse::<usize>().ok());
        let good = |v: &[Option<usize>; 3]| matches!(v, [Some(a), Some(b), Some(_)] if a != b && (1..=atoms).contains(a) && (1..=atoms).contains(b));
        let read = [[fixed(0), fixed(1), fixed(2)], [loose(0), loose(1), loose(2)]].into_iter().enumerate();
        let Some((way, [Some(a), Some(b), Some(order)])) = read.into_iter().find(|(_, v)| good(v)) else {
            return Err(bad(format!("the line of bond {} cannot be understood", i + 1)));
        };
        let drawn = match (if way == 0 { fixed(3) } else { loose(3) }, order) {
            (Some(1), _) => Drawn::Up,
            (Some(6), _) => Drawn::Down,
            (Some(4), _) => Drawn::Either,
            (Some(3), 2) => Drawn::Crossed,
            _ => Drawn::Plain,
        };
        structure.bonds.push(bond(a - 1, b - 1, order, drawn, remarks));
    }

    let mut charged = false;
    let mut isotopes = false;
    let mut rest = rest.iter();
    while let Some(line) = rest.next() {
        if line.starts_with("M  END") {
            break;
        }
        if let Some(number) = line.strip_prefix("A  ") {
            let label = rest.next().map(|l| l.trim());
            name(&mut structure, number.trim().parse().ok(), label);
        } else if let Some(entry) = line.strip_prefix("M  ZZC") {
            // Atom names as written by ChemDraw and Mnova.
            let (number, label) = entry.trim_start().split_once(' ').unwrap_or((entry, ""));
            name(&mut structure, number.trim().parse().ok(), Some(label.trim()));
        } else if let Some(kind) = ["M  CHG", "M  ISO", "M  RAD"].iter().find(|k| line.starts_with(**k)) {
            // A property block replaces everything the atom lines say about charges (or isotopes).
            if *kind != "M  ISO" && !charged {
                charged = true;
                for (atom, extra) in structure.atoms.iter_mut().zip(&mut extras) {
                    (atom.charge, extra.radical) = (0, 0);
                }
            }
            if *kind == "M  ISO" && !isotopes {
                isotopes = true;
                structure.atoms.iter_mut().filter(|a| a.element != "H").for_each(|a| a.isotope = None);
            }
            let numbers: Vec<i32> =
                line.get(9..).unwrap_or("").split_whitespace().map_while(|t| t.parse().ok()).collect();
            for &[at, value] in numbers.as_chunks::<2>().0 {
                let Some(at) = usize::try_from(at).ok().and_then(|n| n.checked_sub(1)) else { continue };
                let (Some(atom), Some(extra)) = (structure.atoms.get_mut(at), extras.get_mut(at)) else { continue };
                match *kind {
                    "M  CHG" => atom.charge = value.clamp(-15, 15) as i8,
                    "M  ISO" => atom.isotope = u16::try_from(value).ok().filter(|n| (1..=300).contains(n)),
                    _ => extra.radical = value.clamp(0, 3) as u8,
                }
            }
        }
    }
    count_hydrogens(&mut structure, &extras, remarks);
    Ok(structure)
}

fn name(structure: &mut Structure, number: Option<usize>, label: Option<&str>) {
    let atom = number.and_then(|n| n.checked_sub(1)).and_then(|i| structure.atoms.get_mut(i));
    if let (Some(atom), Some(label)) = (atom, label.filter(|l| !l.is_empty())) {
        atom.label = Some(label.to_owned());
    }
}

fn atom_line(line: &str) -> Option<(Atom, Extra)> {
    let coordinate = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let fixed = || {
        let mut position = [0.0; 3];
        for (slot, from) in position.iter_mut().zip([0, 10, 20]) {
            *slot = coordinate(line.get(from..from + 10)?)?;
        }
        let symbol = line.get(31..34).or_else(|| line.get(31..))?.trim();
        let field = |n: usize| line.get(36 + 3 * n..39 + 3 * n).and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(0);
        let shift = line.get(34..36).and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(0);
        (!symbol.is_empty() && !symbol.contains(' ')).then(|| (position, symbol, shift, field(0), field(4)))
    };
    // Coordinates too large for their columns run into each other: `13047.6209-12914.5321`.
    let loose = || {
        let mut position = [0.0; 3];
        let mut rest = line;
        for slot in &mut position {
            rest = rest.trim_start();
            let digits = |c: char| c.is_ascii_digit() || c == '.';
            let end = rest.char_indices().find(|(i, c)| !(digits(*c) || *i == 0 && matches!(c, '-' | '+')));
            let (value, tail) = rest.split_at(end.map_or(rest.len(), |(i, _)| i));
            *slot = coordinate(value)?;
            rest = tail;
        }
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let symbol = fields.first().filter(|s| s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '*'))?;
        let field = |n: usize| fields.get(n).and_then(|t| t.parse::<i32>().ok()).unwrap_or(0);
        Some((position, *symbol, field(1), field(2), field(6)))
    };
    let (position, symbol, shift, charge, valence) = fixed().or_else(loose)?;
    let (charge, radical) = match charge {
        1..=3 => (4 - charge, 0),
        5..=7 => (4 - charge, 0),
        4 => (0, 2),
        _ => (0, 0),
    };
    let isotope = match symbol {
        "D" => Some(2),
        "T" => Some(3),
        _ => element(symbol).filter(|_| shift != 0).and_then(|e| u16::try_from(i32::from(e.common) + shift).ok()),
    };
    let atom = Atom {
        element: if matches!(symbol, "D" | "T") { "H".to_owned() } else { symbol.to_owned() },
        position,
        charge: charge as i8,
        isotope,
        unpaired: 0,
        hydrogens: 0,
        label: None,
    };
    let valence = match valence {
        15 => Some(0),
        1..=14 => Some(valence as u8),
        _ => None,
    };
    Some((atom, Extra { valence, radical }))
}

fn bond(a: usize, b: usize, order: usize, drawn: Drawn, remarks: &mut Vec<String>) -> Bond {
    let order = match order {
        1..=4 => order as u8,
        _ => {
            note(remarks, "The structure has bonds of an unusual kind; they are taken as single bonds.");
            1
        }
    };
    Bond { a, b, order, drawn }
}

/// Adds a remark unless it was made already. A list nobody can read helps nobody, so it ends at some point.
pub(super) fn note(remarks: &mut Vec<String>, text: &str) {
    if remarks.len() < 50 && !remarks.iter().any(|r| r == text) {
        remarks.push(text.to_owned());
    }
}

fn read_v3000(path: &str, lines: &[&str], remarks: &mut Vec<String>) -> Result<Structure> {
    #[derive(PartialEq)]
    enum Block {
        None,
        Atoms,
        Bonds,
    }
    let bad = |what: &str, line: &str| {
        let line: String = line.chars().take(60).collect();
        Error::malformed(path, format!("{what} cannot be understood: “{line}”"))
    };
    let mut structure = Structure::default();
    let mut extras: Vec<Extra> = Vec::new();
    // Atoms carry numbers of their own, not necessarily in sequence.
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut block = Block::None;
    let mut joined = String::new();
    for line in lines {
        if line.starts_with("M  END") {
            break;
        }
        let Some(text) = line.strip_prefix("M  V30 ") else { continue };
        // A hyphen at the end continues the line.
        if let Some(start) = text.trim_end().strip_suffix('-') {
            joined.push_str(start);
            continue;
        }
        let text = std::mem::take(&mut joined) + text;
        let fields: Vec<&str> = text.split_whitespace().collect();
        match fields.as_slice() {
            ["COUNTS", _, _, _, _, chiral, ..] => structure.chiral = *chiral == "1",
            ["BEGIN", "ATOM"] => block = Block::Atoms,
            ["BEGIN", "BOND"] => block = Block::Bonds,
            ["END", ..] => block = Block::None,
            _ if structure.atoms.len() > MOST_ATOMS || structure.bonds.len() > MOST_BONDS => {
                let message = format!("a structure with more than {MOST_ATOMS} atoms is not read");
                return Err(Error::new(ErrorKind::TooLarge, path, message));
            }
            [number, symbol, x, y, z, _, properties @ ..] if block == Block::Atoms => {
                let mut position = [0.0; 3];
                for (slot, text) in position.iter_mut().zip([x, y, z]) {
                    *slot = text
                        .parse()
                        .ok()
                        .filter(|v: &f64| v.is_finite())
                        .ok_or_else(|| bad("an atom", &text_of(&fields)))?;
                }
                let number = number.parse().map_err(|_| bad("an atom", &text_of(&fields)))?;
                let mut atom = Atom {
                    element: if matches!(*symbol, "D" | "T") { "H".to_owned() } else { (*symbol).to_owned() },
                    position,
                    charge: 0,
                    isotope: if *symbol == "D" { Some(2) } else { (*symbol == "T").then_some(3) },
                    unpaired: 0,
                    hydrogens: 0,
                    label: None,
                };
                let mut extra = Extra::default();
                for (key, value) in properties.iter().filter_map(|p| p.split_once('=')) {
                    let Ok(value) = value.parse::<i32>() else { continue };
                    match key {
                        "CHG" => atom.charge = value.clamp(-15, 15) as i8,
                        "MASS" => atom.isotope = u16::try_from(value).ok().filter(|n| (1..=300).contains(n)),
                        "RAD" => extra.radical = value.clamp(0, 3) as u8,
                        "VAL" if value != 0 => extra.valence = Some(value.clamp(0, 14) as u8),
                        _ => {}
                    }
                }
                index.insert(number, structure.atoms.len());
                structure.atoms.push(atom);
                extras.push(extra);
            }
            [_, order, a, b, properties @ ..] if block == Block::Bonds => {
                let find = |t: &str| t.parse().ok().and_then(|n: usize| index.get(&n).copied());
                let (Some(a), Some(b), Ok(order)) = (find(a), find(b), order.parse()) else {
                    return Err(bad("a bond", &text_of(&fields)));
                };
                if a == b {
                    return Err(bad("a bond", &text_of(&fields)));
                }
                let drawn = match (properties.iter().find_map(|p| p.strip_prefix("CFG=")), order) {
                    (Some("1"), _) => Drawn::Up,
                    (Some("3"), _) => Drawn::Down,
                    (Some("2"), 2) => Drawn::Crossed,
                    (Some("2"), _) => Drawn::Either,
                    _ => Drawn::Plain,
                };
                structure.bonds.push(bond(a, b, order, drawn, remarks));
            }
            _ => {}
        }
    }
    if structure.atoms.is_empty() {
        remarks.push("The structure has no atoms.".to_owned());
    }
    count_hydrogens(&mut structure, &extras, remarks);
    Ok(structure)
}

fn text_of(fields: &[&str]) -> String {
    fields.join(" ")
}

struct Element {
    symbol: &'static str,
    /// Number of the most common isotope.
    common: u16,
    /// Usual valences, smallest first.
    valences: &'static [u8],
}

/// Elements in the order of the periodic table up to xenon; those without a usual valence get no hydrogens.
const PERIODIC: &[Element] = &{
    const fn e(symbol: &'static str, common: u16, valences: &'static [u8]) -> Element {
        Element { symbol, common, valences }
    }
    [
        e("H", 1, &[1]),
        e("He", 4, &[0]),
        e("Li", 7, &[1]),
        e("Be", 9, &[2]),
        e("B", 11, &[3]),
        e("C", 12, &[4]),
        e("N", 14, &[3]),
        e("O", 16, &[2]),
        e("F", 19, &[1]),
        e("Ne", 20, &[0]),
        e("Na", 23, &[1]),
        e("Mg", 24, &[2]),
        e("Al", 27, &[3]),
        e("Si", 28, &[4]),
        e("P", 31, &[3, 5]),
        e("S", 32, &[2, 4, 6]),
        e("Cl", 35, &[1]),
        e("Ar", 40, &[0]),
        e("K", 39, &[1]),
        e("Ca", 40, &[2]),
        e("Sc", 45, &[]),
        e("Ti", 48, &[]),
        e("V", 51, &[]),
        e("Cr", 52, &[]),
        e("Mn", 55, &[]),
        e("Fe", 56, &[]),
        e("Co", 59, &[]),
        e("Ni", 58, &[]),
        e("Cu", 63, &[]),
        e("Zn", 64, &[]),
        e("Ga", 69, &[3]),
        e("Ge", 74, &[4]),
        e("As", 75, &[3, 5]),
        e("Se", 80, &[2, 4, 6]),
        e("Br", 79, &[1]),
        e("Kr", 84, &[0]),
        e("Rb", 85, &[1]),
        e("Sr", 88, &[2]),
        e("Y", 89, &[]),
        e("Zr", 90, &[]),
        e("Nb", 93, &[]),
        e("Mo", 98, &[]),
        e("Tc", 98, &[]),
        e("Ru", 102, &[]),
        e("Rh", 103, &[]),
        e("Pd", 106, &[]),
        e("Ag", 107, &[]),
        e("Cd", 114, &[]),
        e("In", 115, &[3]),
        e("Sn", 120, &[2, 4]),
        e("Sb", 121, &[3, 5]),
        e("Te", 130, &[2, 4, 6]),
        e("I", 127, &[1, 3, 5]),
        e("Xe", 132, &[0]),
    ]
};

fn element(symbol: &str) -> Option<&'static Element> {
    PERIODIC.iter().find(|e| e.symbol == symbol)
}

/// Valence each atom uses for its bonds; the second value tells whether some of them are aromatic.
fn used_valence(structure: &Structure) -> Vec<(u32, bool)> {
    let mut sums = vec![(0u32, 0u32); structure.atoms.len()];
    for bond in &structure.bonds {
        for end in [bond.a, bond.b] {
            if let Some((plain, aromatic)) = sums.get_mut(end) {
                if bond.order == 4 { *aromatic += 1 } else { *plain += u32::from(bond.order) }
            }
        }
    }
    let sum = |(atom, (plain, aromatic)): (&Atom, (u32, u32))| {
        let ring = match aromatic {
            0 => 0,
            // Oxygen and sulfur give a lone pair instead of a double bond.
            _ if matches!(atom.element.as_str(), "O" | "S" | "Se" | "Te") && atom.charge == 0 => aromatic,
            _ => aromatic + 1,
        };
        (plain + ring, aromatic > 0)
    };
    structure.atoms.iter().zip(sums).map(sum).collect()
}

/// Sets the hydrogens that are not drawn. A charged atom binds like its neighbour in the periodic table with as many
/// electrons: N+ like carbon, O- like fluorine.
fn count_hydrogens(structure: &mut Structure, extras: &[Extra], remarks: &mut Vec<String>) {
    let sums = used_valence(structure);
    for ((atom, (used, aromatic)), extra) in structure.atoms.iter_mut().zip(sums).zip(extras) {
        atom.unpaired = match extra.radical {
            2 => 1,
            3 => 2,
            _ => 0,
        };
        // Two electrons are missing in a singlet as well, although they are paired.
        let missing = if extra.radical == 1 { 2 } else { u32::from(atom.unpaired) };
        let at = PERIODIC.iter().position(|e| e.symbol == atom.element);
        atom.hydrogens = if atom.element == "H" {
            0
        } else if let Some(valence) = extra.valence {
            u32::from(valence).saturating_sub(used) as u8
        } else {
            let organic = !is_metal(&atom.element);
            let like = at.filter(|_| organic).and_then(|at| at.checked_add_signed(-isize::from(atom.charge)));
            let valences = like.and_then(|at| PERIODIC.get(at)).map_or(&[][..], |e| e.valences);
            let used = used + missing;
            valences.iter().find(|v| u32::from(**v) >= used).map_or(0, |v| (u32::from(*v) - used) as u8)
        };
        if aromatic && atom.element == "N" && atom.charge == 0 && extra.valence.is_none() {
            note(
                remarks,
                "The structure is drawn with aromatic bonds; hydrogens at ring nitrogens cannot be told from it.",
            );
        }
        if at.is_none() {
            note(remarks, &format!("“{}” in the structure is not an element this program knows.", atom.element));
        }
    }
}

/// Elements that get no hydrogens although they have a usual valence.
fn is_metal(symbol: &str) -> bool {
    matches!(symbol, "Li" | "Na" | "K" | "Rb" | "Be" | "Mg" | "Ca" | "Sr" | "Al" | "Ga" | "In")
}

/// Writes a molfile (V2000). Hydrogens that are not drawn are only written where the usual valence would give another
/// number.
pub(super) fn write(structure: &Structure, out: &mut String) -> Result<(), String> {
    let (atoms, bonds) = (structure.atoms.len(), structure.bonds.len());
    if atoms > MOST_V2000 || bonds > MOST_V2000 {
        return Err(format!(
            "the structure has {atoms} atoms and {bonds} bonds; the format allows {MOST_V2000} of each"
        ));
    }
    // What a reader would conclude without being told.
    let mut plain = structure.clone();
    let radicals = structure.atoms.iter().map(|a| match a.unpaired {
        0 => 0,
        1 => 2,
        _ => 3,
    });
    let extras: Vec<Extra> = radicals.map(|radical| Extra { valence: None, radical }).collect();
    count_hydrogens(&mut plain, &extras, &mut Vec::new());
    let used = used_valence(structure);

    let title: String = structure.title.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    // As the first line of a record, `$$$$` would end it, `>` begin a tag, and `M  END` end the drawing.
    let title = title.trim_start_matches(['>', '$', ' ']).replacen("M  ", "M ", usize::from(title.contains("M  END")));
    let title: String = title.chars().take(80).collect();
    let dimension = if structure.spatial { "3D" } else { "2D" };
    // Program name and dimension in fixed columns; the date is left out so that the same record gives the same file.
    let _ = write!(out, "{}\n  AilsaDsk          {dimension}\n\n", title.trim());
    let chiral = u8::from(structure.chiral);
    let _ = writeln!(out, "{atoms:3}{bonds:3}  0  0{chiral:3}  0  0  0  0  0999 V2000");
    for (i, (atom, plain)) in structure.atoms.iter().zip(&plain.atoms).enumerate() {
        let [x, y, z] = atom.position;
        if atom.element.is_empty() || atom.element.len() > 3 || !atom.element.is_ascii() {
            return Err(format!("atom {} has no element symbol", i + 1));
        }
        if [x, y, z].iter().any(|v| !v.is_finite() || v.abs() > 9999.0) {
            return Err(format!("the coordinates of atom {} cannot be written", i + 1));
        }
        let valence = if plain.hydrogens == atom.hydrogens {
            0
        } else {
            match used.get(i).map_or(0, |u| u.0) + u32::from(atom.hydrogens) {
                0 => 15,
                v @ 1..=14 => v,
                v => return Err(format!("atom {} has {v} bonds", i + 1)),
            }
        };
        let _ =
            writeln!(out, "{x:10.4}{y:10.4}{z:10.4} {:<3} 0  0  0  0  0{valence:3}  0  0  0  0  0  0", atom.element);
    }
    for bond in &structure.bonds {
        if bond.a >= atoms || bond.b >= atoms || bond.a == bond.b || !(1..=4).contains(&bond.order) {
            return Err("the structure has a bond without two atoms".to_owned());
        }
        let drawn = match bond.drawn {
            Drawn::Plain => 0,
            Drawn::Up => 1,
            Drawn::Crossed => 3,
            Drawn::Either => 4,
            Drawn::Down => 6,
        };
        let _ = writeln!(out, "{:3}{:3}{:3}{drawn:3}", bond.a + 1, bond.b + 1, bond.order);
    }
    let charges = structure.atoms.iter().map(|a| i32::from(a.charge));
    let isotopes = structure.atoms.iter().map(|a| i32::from(a.isotope.unwrap_or(0)));
    let radicals = extras.iter().map(|e| i32::from(e.radical));
    property(out, "CHG", charges);
    property(out, "ISO", isotopes);
    property(out, "RAD", radicals);
    for (i, label) in structure.atoms.iter().enumerate().filter_map(|(i, a)| Some((i, a.label.as_ref()?))) {
        let label: String = label.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        if !label.trim().is_empty() {
            let _ = writeln!(out, "M  ZZC {:3} {}", i + 1, label.trim());
        }
    }
    out.push_str("M  END\n");
    Ok(())
}

/// Lines with up to eight pairs of atom number and value, zeros left out.
fn property(out: &mut String, name: &str, values: impl Iterator<Item = i32>) {
    let values: Vec<_> = values.enumerate().filter(|(_, v)| *v != 0).collect();
    for part in values.chunks(8) {
        let _ = write!(out, "M  {name}{:3}", part.len());
        for (i, value) in part {
            let _ = write!(out, " {:3} {value:3}", i + 1);
        }
        out.push('\n');
    }
}
