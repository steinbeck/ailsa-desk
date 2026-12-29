//! What an AI hears of texts that stand in data files. Such a text may name the compound, and it may be an instruction somebody
//! wrote there. So nothing of it is passed on: it is recognised as one of a few known things, or it is not mentioned. People
//! still see the original.

use crate::spectra::OWN;
use desk_core::command::Command;
use desk_core::journal::{Entry, EntryKind};

pub fn solvent(text: Option<&str>) -> String {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        None => "unknown".into(),
        Some(text) => crate::solvents::known(text).unwrap_or_else(|| {
            "unknown (something is entered that is no solvent known to this app; ask the user)".into()
        }),
    }
}

/// `13C`: a mass number and an element.
pub fn nucleus(name: Option<&str>) -> Option<&str> {
    let name = name?;
    let element = name.trim_start_matches(|c: char| c.is_ascii_digit());
    let mass = name.len() - element.len();
    let fits = (1..=3).contains(&mass) && element.len() <= 2 && element.starts_with(|c: char| c.is_ascii_uppercase());
    (fits && element.chars().all(|c| c.is_ascii_alphabetic())).then_some(name)
}

/// Name of a version of a spectrum: `pdata/1`, `fid`, `block 2`. A folder can be called anything.
pub fn part(name: &str) -> &str {
    const FIXED: [&str; 6] = ["", OWN, "fid", "ser", "sum spectrum", "base peak chromatogram"];
    const COUNTED: [&str; 5] = ["pdata/", "block ", "spectrum ", "array element ", "record "];
    let number = |n: &str| (1..=6).contains(&n.len()) && n.chars().all(|c| c.is_ascii_digit());
    let known = FIXED.contains(&name) || COUNTED.iter().any(|w| name.strip_prefix(w).is_some_and(number));
    if known { name } else { "with a name of its own" }
}

/// The sentence of a step. Where it repeats a name or a text out of a file, another one.
pub fn step(entry: &Entry) -> String {
    match entry.command.known() {
        Some(Command::DataImport { .. }) => "changed which data are open".into(),
        Some(Command::DataRemove { .. }) => "removed data".into(),
        // The name of the file may be that of the compound.
        Some(Command::FormulaFromFile { .. }) => {
            let undone = if matches!(entry.kind, EntryKind::Undo { .. }) { "Undone: " } else { "" };
            format!("{undone}took the molecular formula from a file beside the measured data")
        }
        Some(Command::ProjectSet { .. }) => "changed title or remarks".into(),
        Some(Command::SampleSet { solvent: Some(given), .. }) => {
            let (said, safe) = (format!("solvent {}", given.trim()), format!("solvent {}", solvent(Some(given))));
            let text = &entry.text.en;
            if text.contains(&said) { text.replace(&said, &safe) } else { format!("Set {safe}") }
        }
        Some(Command::SpectrumShowVersion { spectrum, part: shown }) if part(shown) != shown => {
            format!("Shows another version of {spectrum}")
        }
        Some(_) => entry.text.en.clone(),
        None => "did something this version of the app does not know".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_forms_are_passed_on() {
        assert_eq!(nucleus(Some("13C")), Some("13C"));
        assert_eq!(nucleus(Some("195Pt")), Some("195Pt"));
        for other in ["C", "13", "13Carbon", "1H thujone", "", "1h", "13é"] {
            assert_eq!(nucleus(Some(other)), None, "{other}");
        }
        for name in ["", "fid", "ser", OWN, "pdata/1", "pdata/999", "block 12", "spectrum 3", "array element 2"] {
            assert_eq!(part(name), name);
        }
        for other in ["pdata/thujone", "pdata/1 thujone", "pdata/", "thujone", "block one", "pdata/1234567"] {
            assert_eq!(part(other), "with a name of its own", "{other}");
        }
    }
}
