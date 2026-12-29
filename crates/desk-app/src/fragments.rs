//! Fragments ready to be used: read from text, taken from a small collection of our own, or from the skeletons that come
//! with LSD. All of them get coordinates, so that they can be drawn and changed.

use crate::app::App;
use case_engine::lsd::read_fragment;
use case_engine::pattern::{self, Ignored, Pattern, PatternError};
use desk_core::exec::Refusal;
use desk_core::model::{FragmentAtom, FragmentBond, Hybrid};
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ts_rs::TS;

/// Length of a bond in the coordinates of a drawing, the same as in structures.
const BOND: f64 = 1.5;

/// A fragment that is not part of the project yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Sketch {
    pub name: Text,
    pub atoms: Vec<FragmentAtom>,
    pub bonds: Vec<FragmentBond>,
    /// What the text said and a fragment does not hold.
    pub ignored: Vec<Text>,
    /// What stands there now in place of what was typed.
    pub rewritten: Option<Text>,
}

/// A building block offered for use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Block {
    pub key: String,
    pub name: Text,
    pub group: Text,
    /// Elements beside carbon it needs.
    pub elements: Vec<String>,
}

/// `(key, English, German, pattern)`. Hydrogens are stated where they belong to the name; the rest stays open.
type Entry = (&'static str, &'static str, &'static str, &'static str);

const GROUPS: &[(&str, &str, &[Entry])] = &[
    (
        "With oxygen",
        "Mit Sauerstoff",
        &[
            ("carbonyl", "C=O", "C=O", "C=O"),
            ("ketone", "Ketone", "Keton", "CC(=O)C"),
            ("aldehyde", "Aldehyde", "Aldehyd", "C[CH]=O"),
            ("acid", "Carboxylic acid", "Carbonsäure", "CC(=O)[OH]"),
            ("ester", "Ester", "Ester", "CC(=O)OC"),
            ("acetate", "Acetate", "Acetat", "[CH3]C(=O)OC"),
            ("enone", "α,β-Unsaturated ketone", "α,β-ungesättigtes Keton", "C=CC(=O)C"),
            ("lactone5", "γ-Lactone", "γ-Lacton", "O=C1CCCO1"),
            ("lactone6", "δ-Lactone", "δ-Lacton", "O=C1CCCCO1"),
            ("hydroxyl", "Hydroxyl on carbon", "Hydroxyl an Kohlenstoff", "C[OH]"),
            ("methoxy", "Methoxy", "Methoxy", "[CH3]OC"),
            ("dioxole", "Methylenedioxy", "Methylendioxy", "O1[CH2]Oc2ccccc12"),
            ("epoxide", "Epoxide", "Epoxid", "C1CO1"),
            ("acetal", "Acetal", "Acetal", "COCOC"),
            ("peroxide", "Peroxide O–O", "Peroxid O–O", "COOC"),
        ],
    ),
    (
        "With nitrogen or sulfur",
        "Mit Stickstoff oder Schwefel",
        &[
            ("amide", "Amide", "Amid", "CC(=O)N"),
            ("amine", "Amine C–N", "Amin C–N", "C[N^3]C"),
            ("nitrile", "Nitrile", "Nitril", "CC#N"),
            ("nitro", "Nitro group", "Nitrogruppe", "CN(=O)=O"),
            ("nn", "N–N bond", "N–N-Bindung", "NN"),
            ("no", "N–O bond", "N–O-Bindung", "NO"),
            ("thioether", "Thioether", "Thioether", "CSC"),
            ("sulfoxide", "Sulfoxide", "Sulfoxid", "CS(=O)C"),
            ("sulfone", "Sulfone", "Sulfon", "CS(=O)(=O)C"),
        ],
    ),
    (
        "Aromatic rings",
        "Aromatische Ringe",
        &[
            ("benzene", "Benzene ring", "Benzolring", "c1ccccc1"),
            ("phenol", "Phenol", "Phenol", "c1ccccc1[OH]"),
            ("para", "1,4-Disubstituted benzene", "1,4-disubstituiertes Benzol", "Cc1[cH][cH]c(C)[cH][cH]1"),
            ("furan", "Furan", "Furan", "c1ccoc1"),
            ("pyrrole", "Pyrrole", "Pyrrol", "c1ccnc1"),
            ("thiophene", "Thiophene", "Thiophen", "c1ccsc1"),
            ("pyridine", "Pyridine", "Pyridin", "c1ccncc1"),
            ("indole", "Indole", "Indol", "c1ccc2nccc2c1"),
        ],
    ),
    (
        "Carbon only",
        "Nur Kohlenstoff",
        &[
            ("ethyl", "Ethyl", "Ethyl", "[CH3][CH2]"),
            ("isopropyl", "Isopropyl", "Isopropyl", "[CH3][CH][CH3]"),
            ("gem", "Geminal dimethyl", "Geminales Dimethyl", "[CH3][CH0][CH3]"),
            ("tbutyl", "tert-Butyl", "tert-Butyl", "[CH3][CH0]([CH3])[CH3]"),
            ("vinyl", "Terminal C=CH2", "Endständiges C=CH2", "C=[CH2]"),
            ("isopropenyl", "Isopropenyl", "Isopropenyl", "[CH3][CH0]=[CH2]"),
            ("prenyl", "Prenyl", "Prenyl", "[CH3]C([CH3])=[CH][CH2]"),
            ("alkyne", "C≡C", "C≡C", "C#C"),
            ("allene", "Allene C=C=C", "Allen C=C=C", "C=C=C"),
            ("ring3", "Three-membered ring", "Dreiring", "C1CC1"),
            ("ring4", "Four-membered ring", "Vierring", "C1CCC1"),
            ("ring5", "Five-membered ring", "Fünfring", "C1CCCC1"),
            ("ring6", "Six-membered ring", "Sechsring", "C1CCCCC1"),
        ],
    ),
];

fn hybrid(n: u8) -> Hybrid {
    match n {
        1 => Hybrid::Sp,
        2 => Hybrid::Sp2,
        _ => Hybrid::Sp3,
    }
}

fn position(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn sketch(app: &App, name: Text, pattern: Pattern) -> Sketch {
    let ignored = pattern.ignored.iter().map(|i| match i {
        Ignored::Stereo => text!("the stereochemistry", "die Stereochemie"),
        Ignored::Isotope => text!("the isotopes", "die Isotope"),
    });
    let ignored = ignored.collect();
    let rewritten = pattern.rewritten.then(|| {
        text!(
            "N⁺–O⁻, S⁺–O⁻ and P⁺–O⁻ are written as double bonds without charges here. It is the same group.",
            "N⁺–O⁻, S⁺–O⁻ und P⁺–O⁻ stehen hier als Doppelbindung ohne Ladungen. Es ist dieselbe Gruppe."
        )
    });
    let atoms = pattern.atoms.into_iter().map(|a| FragmentAtom {
        element: a.element.unwrap_or_else(|| "*".into()),
        hybrid: a.hybrid.into_iter().map(hybrid).collect(),
        hydrogens: a.hydrogens,
        is: None,
        x: 0.0,
        y: 0.0,
    });
    let bonds = pattern.bonds.into_iter().map(|(a, b, order)| FragmentBond { a: position(a), b: position(b), order });
    let (mut atoms, bonds): (Vec<_>, Vec<_>) = (atoms.collect(), bonds.collect());
    arrange(app, &mut atoms, &bonds);
    Sketch { name, atoms, bonds, ignored, rewritten }
}

/// Gives the atoms new places in the plane.
pub fn arrange(app: &App, atoms: &mut [FragmentAtom], bonds: &[FragmentBond]) {
    let places = laid_out(app, atoms, bonds).unwrap_or_else(|| in_a_circle(atoms.len()));
    for (atom, (x, y)) in atoms.iter_mut().zip(places) {
        (atom.x, atom.y) = (x, y);
    }
}

/// Places from the chemistry service. It gets a molecule with the same connections; what the atoms are does not matter for
/// the plane, and open valences would only be in the way.
fn laid_out(app: &App, atoms: &[FragmentAtom], bonds: &[FragmentBond]) -> Option<Vec<(f64, f64)>> {
    let neighbours = |i: u32| bonds.iter().filter(|b| b.a == i || b.b == i).count();
    let stand_in = |i: u32| if neighbours(i) > 4 { "S" } else { "C" };
    let atoms_there: Vec<Value> = (0..position(atoms.len()))
        .map(|i| json!({ "id": i + 1, "element": stand_in(i), "h": 0, "charge": 0 }))
        .collect();
    let bonds: Vec<Value> = bonds.iter().map(|b| json!({ "a": b.a + 1, "b": b.b + 1, "order": 1 })).collect();
    let mol = json!({ "mol": { "atoms": atoms_there, "bonds": bonds } });
    let answer = app.chem.call("mol.layout", mol, Duration::from_secs(10)).ok()?;
    let list = answer.get("atoms")?.as_array()?;
    let place = |i: usize| {
        let atom = list.iter().find(|a| a.get("id").and_then(Value::as_u64) == Some(i as u64 + 1))?;
        Some((atom.get("x")?.as_f64()?, atom.get("y")?.as_f64()?))
    };
    (0..atoms.len()).map(place).collect()
}

/// Good enough to be sorted out by hand, for as long as there is no chemistry service.
fn in_a_circle(n: usize) -> Vec<(f64, f64)> {
    let turn = std::f64::consts::TAU / f64::from(position(n.max(1)));
    let radius = if n < 2 { 0.0 } else { BOND / 2.0 / (turn / 2.0).sin() };
    (0..n).map(|i| f64::from(position(i)) * turn).map(|a| (radius * a.sin(), radius * a.cos())).collect()
}

/// Reads `CC(=O)O`, `[CH3]c1ccccc1`: SMILES with the part of SMARTS a fragment can hold.
pub fn read(app: &App, typed: &str) -> Result<Sketch, Refusal> {
    let pattern = pattern::read(typed).map_err(|e| {
        Refusal::invalid(match e {
            PatternError::Empty => text!("Type a fragment first.", "Gib zuerst ein Fragment ein."),
            PatternError::Unknown { text, at } => text!(
                "“{}” (character {}) is not possible in a fragment.",
                "„{}“ (Zeichen {}) ist in einem Fragment nicht möglich."; text, at
            ),
            PatternError::Open => text!("A bracket is not closed.", "Eine Klammer ist nicht geschlossen."),
            PatternError::Ring(n) => text!(
                "The ring with the number {} is not closed.", "Der Ring mit der Nummer {} ist nicht geschlossen."; n
            ),
            PatternError::NoRing(letter) => text!(
                "The small letter “{}” stands for an atom of an aromatic ring. Write the whole ring, for example c1ccccc1.",
                "Der Kleinbuchstabe „{}“ steht für ein Atom eines aromatischen Rings. Schreib den ganzen Ring, zum Beispiel c1ccccc1.";
                letter
            ),
            PatternError::Charge { text, .. } => text!(
                "A fragment cannot hold the charge of “{text}”. Only N⁺, S⁺ or P⁺ beside O⁻ can be read, as in a nitro group. Write the atom without its charge; it then stands for every atom with these bonds, charged or not.",
                "Die Ladung von „{text}“ passt nicht in ein Fragment. Lesen lässt sich nur N⁺, S⁺ oder P⁺ neben O⁻, wie in einer Nitrogruppe. Schreib das Atom ohne Ladung; dann steht es für jedes Atom mit diesen Bindungen, ob geladen oder nicht."
            ),
            PatternError::Pieces => text!(
                "The fragment consists of separate pieces; add them one by one.",
                "Das Fragment besteht aus getrennten Teilen; bitte einzeln hinzufügen."
            ),
        })
    })?;
    Ok(sketch(app, Text::default(), pattern))
}

/// Folder with the skeletons LSD comes with, beside the program or where our engine archive has it.
fn skeletons(app: &App) -> Option<PathBuf> {
    let folder = app.places.lsd.as_ref()?.parent()?;
    [folder.join("Filters"), folder.join("../share/lsd/Filters")]
        .into_iter()
        .map(|f| f.join("TERPENES"))
        .find(|f| f.is_dir())
}

/// Classes of skeletons as LSD sorts them: name of the folder, English, German.
const CLASSES: [(&str, &str, &str); 3] = [
    ("MONOTERP", "Skeletons: monoterpenes", "Skelette: Monoterpene"),
    ("SESQUITERP", "Skeletons: sesquiterpenes", "Skelette: Sesquiterpene"),
    ("DITERP", "Skeletons: diterpenes", "Skelette: Diterpene"),
];

/// Everything that can be taken from the shelf. The skeletons are Jean-Marc Nuzillard's and stay in the files of LSD.
pub fn blocks(app: &App) -> Vec<Block> {
    let mut list = Vec::new();
    for (en, de, entries) in GROUPS {
        let group = Text::new(*en, *de);
        for (key, name, namen, text) in *entries {
            let atoms = pattern::read(text).map(|p| p.atoms).unwrap_or_default();
            let mut elements: Vec<String> = atoms.into_iter().filter_map(|a| a.element).filter(|e| e != "C").collect();
            elements.sort_unstable();
            elements.dedup();
            list.push(Block { key: (*key).into(), name: Text::new(*name, *namen), group: group.clone(), elements });
        }
    }
    let Some(folder) = skeletons(app) else { return list };
    for (class, en, de) in CLASSES {
        let Ok(names) = std::fs::read_to_string(folder.join(class).join("toc")) else { continue };
        // Line n of the list belongs to the file n.
        let mut found: Vec<Block> = names
            .lines()
            .enumerate()
            .filter(|(_, name)| !name.trim().is_empty())
            .map(|(i, name)| Block {
                key: format!("{class}/{}", i + 1),
                name: Text::same(readable(name.trim())),
                group: Text::new(en, de),
                elements: Vec::new(),
            })
            .collect();
        found.sort_by(|a, b| a.name.en.cmp(&b.name.en));
        list.append(&mut found);
    }
    list
}

/// `7,9,10TRINOR-PINANE` in small letters; the places of the atoms stay as they are.
fn readable(name: &str) -> String {
    let small = name.to_lowercase().replace("->", "→");
    let first = small.find(|c: char| c.is_alphabetic());
    match first {
        Some(0) => small[..1].to_uppercase() + &small[1..],
        _ => small,
    }
}

pub fn block(app: &App, key: &str) -> Result<Sketch, Refusal> {
    let missing = || Refusal {
        code: "not_found".into(),
        text: text!("There is no building block “{}”.", "Den Baustein „{}“ gibt es nicht."; key),
    };
    let ours = GROUPS.iter().flat_map(|(_, _, entries)| entries.iter()).find(|e| e.0 == key);
    if let Some((_, en, de, text)) = ours {
        return Ok(sketch(app, Text::new(*en, *de), pattern::read(text).map_err(|_| missing())?));
    }
    // Only names from our own list lead to a file.
    let known = blocks(app).into_iter().find(|b| b.key == key).ok_or_else(missing)?;
    let (class, number) = key.split_once('/').ok_or_else(missing)?;
    let file = skeletons(app).ok_or_else(missing)?.join(class).join(format!("file{number}"));
    let pattern = std::fs::read_to_string(Path::new(&file)).ok().and_then(|t| read_fragment(&t)).ok_or_else(missing)?;
    Ok(sketch(app, known.name, pattern))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn every_block_of_our_own_can_be_read() {
        let mut keys = std::collections::HashSet::new();
        for (key, _, _, text) in GROUPS.iter().flat_map(|(_, _, entries)| entries.iter()) {
            let pattern = pattern::read(text).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert!(pattern.ignored.is_empty() && pattern.atoms.len() > 1, "{key}");
            assert!(keys.insert(key), "{key} twice");
        }
    }

    #[test]
    fn names_of_skeletons_become_readable() {
        assert_eq!(readable("BORNANE"), "Bornane");
        assert_eq!(readable("7,9,10TRINOR-PINANE"), "7,9,10trinor-pinane");
        assert_eq!(readable("7(->6)-BORNANE"), "7(→6)-bornane");
    }

    #[test]
    fn a_circle_has_bonds_of_the_usual_length() {
        let p = in_a_circle(6);
        assert!(((p[0].0 - p[1].0).hypot(p[0].1 - p[1].1) - BOND).abs() < 1e-9);
        assert_eq!(in_a_circle(1), [(0.0, 0.0)]);
    }
}
