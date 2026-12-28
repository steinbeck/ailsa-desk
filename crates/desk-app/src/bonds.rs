//! Numbers of bonds in words, for the elements where more than one is common: what was assumed, and what else is possible.

use desk_core::text;
use desk_core::text::Text;

/// What a number of bonds means to a chemist, in the plural: `sulfoxides`.
fn stands_for(element: &str, bonds: u8) -> Text {
    match (element, bonds) {
        ("S", 2) => text!("thiols, thioethers, thiophenes", "Thiolen, Thioethern, Thiophenen"),
        ("S", 4) => text!("sulfoxides", "Sulfoxiden"),
        ("S", 6) => text!("sulfones, sulfonamides, sulfates", "Sulfonen, Sulfonamiden, Sulfaten"),
        ("N", 3) => text!("amines, amides, imines", "Aminen, Amiden, Iminen"),
        ("N", 5) => text!("nitro groups and N-oxides", "Nitrogruppen und N-Oxiden"),
        ("P", 3) => text!("phosphines and phosphites", "Phosphanen und Phosphiten"),
        ("P", 5) => text!("phosphates, phosphonates, phosphine oxides", "Phosphaten, Phosphonaten, Phosphanoxiden"),
        _ => Text::default(),
    }
}

/// What is left out if an element has only the usual number of bonds.
pub fn left_out(element: &str) -> Text {
    match element {
        "S" => text!("no sulfoxide, no sulfone, no sulfonamide", "kein Sulfoxid, kein Sulfon, kein Sulfonamid"),
        "N" => text!("no nitro group, no N-oxide", "keine Nitrogruppe, kein N-Oxid"),
        "P" => text!("no phosphate, no phosphine oxide", "kein Phosphat, kein Phosphanoxid"),
        _ => Text::default(),
    }
}

pub fn usual(element: &str) -> u8 {
    case_engine::formula::valence(element).and_then(|v| u8::try_from(v).ok()).unwrap_or(0)
}

/// `S1 has two bonds …` for atoms of one element whose number of bonds is settled; `None` for the usual number.
pub fn settled(element: &str, atoms: &[(String, Option<u8>)]) -> Text {
    let mut numbers: Vec<Option<u8>> = atoms.iter().map(|a| a.1).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let one = |n: &Option<u8>| {
        let names: Vec<String> = atoms.iter().filter(|a| a.1 == *n).map(|a| a.0.clone()).collect();
        let (en, de) = crate::checks::both(&names);
        let bonds = n.unwrap_or_else(|| usual(element));
        let what = stands_for(element, bonds);
        let (has, hat) = if names.len() == 1 { ("has", "hat") } else { ("have", "haben") };
        let mut text = Text::new(
            format!("{en} {has} {bonds} bonds, as in {}", what.en),
            format!("{de} {hat} {bonds} Bindungen wie in {}", what.de),
        );
        if n.is_none() {
            let out = left_out(element);
            text = Text::new(format!("{}: {}", text.en, out.en), format!("{}: {}", text.de, out.de));
        }
        text
    };
    let all: Vec<Text> = numbers.iter().map(one).collect();
    let join = |side: fn(&Text) -> &String| all.iter().map(|t| side(t).as_str()).collect::<Vec<_>>().join("; ");
    Text::new(join(|t| &t.en), join(|t| &t.de))
}
