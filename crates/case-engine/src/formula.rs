//! Molecular formulas.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Usual valence and monoisotopic mass (IUPAC/AME values, u) of the elements LSD and the app know.
const ELEMENTS: &[(&str, i32, f64)] = &[
    ("H", 1, 1.007_825_032),
    ("B", 3, 11.009_305_4),
    ("C", 4, 12.0),
    ("N", 3, 14.003_074_004),
    ("O", 2, 15.994_914_620),
    ("F", 1, 18.998_403_163),
    ("Si", 4, 27.976_926_535),
    ("P", 3, 30.973_761_998),
    ("S", 2, 31.972_071_174),
    ("Cl", 1, 34.968_852_68),
    ("Br", 1, 78.918_337_6),
    ("I", 1, 126.904_471_9),
];

pub fn valence(element: &str) -> Option<i32> {
    ELEMENTS.iter().find(|e| e.0 == element).map(|e| e.1)
}

/// Numbers of bonds that are common beside the usual one: 4 in a sulfoxide, 6 in a sulfone, 5 for nitrogen in a nitro group or
/// an N-oxide written without charges, 5 for phosphorus in phosphates and phosphine oxides.
pub fn other_valences(element: &str) -> &'static [u8] {
    match element {
        "S" => &[4, 6],
        "N" | "P" => &[5],
        _ => &[],
    }
}

/// Hybridisation (1 for sp, 2 for sp2, 3 for sp3) in the groups [`other_valences`] stands for: one double bond in a sulfoxide,
/// two in a sulfone, one or two at the nitrogen of an N-oxide, one at P=O. Empty for the usual number of bonds.
pub fn hybrid_with(element: &str, valence: u8) -> &'static [u8] {
    match (element, valence) {
        ("S", 4) | ("P", 5) => &[2],
        ("S", 6) => &[1],
        ("N", 5) => &[1, 2],
        _ => &[],
    }
}

/// The elements the double bonds of an unusual number of bonds lead to, and how many there are at least: S=O and S=N in
/// sulfoxides, sulfones and sulfoximines, N=O in nitro groups and N-oxides, P=O and its relatives. Ylides are written with
/// charges. Each list begins with the one before it.
pub fn group(element: &str, valence: u8) -> Option<(&'static [&'static str], u8)> {
    match (element, valence) {
        ("S", 4) => Some((&["O", "N"], 1)),
        ("S", 6) => Some((&["O", "N"], 2)),
        ("N", 5) => Some((&["O"], 1)),
        ("P", 5) => Some((&["O", "N", "S"], 1)),
        _ => None,
    }
}

pub fn monoisotopic_mass(element: &str) -> Option<f64> {
    ELEMENTS.iter().find(|e| e.0 == element).map(|e| e.2)
}

pub fn is_known_element(element: &str) -> bool {
    valence(element).is_some()
}

/// Takes the charge off the end of a formula: `C5H14NO+`, `[C5H14NO]+`, `C5H14NO⁺`, `C4H4O4-2`, `C4H4O4^2-`, `C4H4O4 2-`. In
/// `C5H9N2+` the 2 belongs to the nitrogen. Without a sign at the end there is nothing to take off.
pub fn split_charge(text: &str) -> (String, Option<i8>) {
    let plain: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '⁺' | '＋' => '+',
            '⁻' | '−' | '–' => '-',
            _ => c,
        })
        .collect();
    let sign = |c: char| match c {
        '+' => Some(1),
        '-' => Some(-1),
        _ => None,
    };
    let superscript = |c: char| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|s| s == c).and_then(|n| i8::try_from(n).ok());
    let small = |c: char| c.to_digit(10).and_then(|n| i8::try_from(n).ok());
    let end = |rest: &str| rest.trim().trim_start_matches('[').trim_end_matches(']').trim().to_owned();
    let Some((at, last)) = plain.char_indices().last() else { return (plain, None) };
    // The number behind the sign: C4H4O4-2, C4H4O4⁻²
    if let Some(n) = small(last).or_else(|| superscript(last))
        && let Some((before, s)) = plain[..at].char_indices().last()
        && let Some(s) = sign(s)
    {
        return (end(&plain[..before]), Some(s * n));
    }
    let Some(s) = sign(last) else { return (plain, None) };
    let rest = &plain[..at];
    let Some((before, c)) = rest.char_indices().last() else { return (plain, None) };
    // The number in front of it, if it cannot belong to an element: C4H4O4²⁻, C4H4O4^2-, C4H4O4 2-
    let apart = rest[..before].chars().last().is_some_and(|c| c == '^' || c == ']' || c.is_whitespace());
    match superscript(c).or_else(|| small(c).filter(|_| apart)) {
        Some(n) => (end(rest[..before].trim_end_matches('^')), Some(s * n)),
        None => (end(rest), Some(s)),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formula(BTreeMap<String, u32>);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormulaError {
    #[error("“{0}” is not a molecular formula")]
    Syntax(String),
    #[error("the element {0} is not supported")]
    Element(String),
}

impl Formula {
    /// Reads `C10H14O2`; spaces are ignored, repeated elements are added up.
    pub fn parse(text: &str) -> Result<Self, FormulaError> {
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let bad = || FormulaError::Syntax(text.to_owned());
        let mut counts = BTreeMap::new();
        let mut i = 0;
        while let Some(&c) = chars.get(i) {
            if !c.is_ascii_uppercase() {
                return Err(bad());
            }
            let mut element = String::from(c);
            i += 1;
            while let Some(&c) = chars.get(i).filter(|c| c.is_ascii_lowercase()) {
                element.push(c);
                i += 1;
            }
            let mut digits = String::new();
            while let Some(&c) = chars.get(i).filter(|c| c.is_ascii_digit()) {
                digits.push(c);
                i += 1;
            }
            let count: u32 = if digits.is_empty() { 1 } else { digits.parse().map_err(|_| bad())? };
            if !is_known_element(&element) {
                return Err(FormulaError::Element(element));
            }
            if count == 0 || count > 999 {
                return Err(bad());
            }
            *counts.entry(element).or_insert(0) += count;
        }
        if counts.is_empty() { Err(bad()) } else { Ok(Self(counts)) }
    }

    /// Formula with the given numbers of atoms; elements the app does not know and zeros are left out.
    pub fn from_counts<'a>(counts: impl IntoIterator<Item = (&'a str, u32)>) -> Self {
        let mut map = BTreeMap::new();
        for (element, n) in counts.into_iter().filter(|(e, n)| *n > 0 && is_known_element(e)) {
            *map.entry(element.to_owned()).or_insert(0) += n;
        }
        Self(map)
    }

    pub fn count(&self, element: &str) -> u32 {
        self.0.get(element).copied().unwrap_or(0)
    }

    pub fn elements(&self) -> impl Iterator<Item = (&str, u32)> {
        self.0.iter().map(|(e, n)| (e.as_str(), *n))
    }

    pub fn heavy_atoms(&self) -> u32 {
        self.elements().filter(|(e, _)| *e != "H").map(|(_, n)| n).sum()
    }

    /// Double bond equivalents (rings plus double bonds) times two, for usual valences and the given charge.
    /// An odd or negative value means that no closed-shell molecule has this formula.
    pub fn unsaturation_doubled(&self, charge: i32) -> i32 {
        let atoms: i32 = self
            .elements()
            .map(|(e, n)| (valence(e).unwrap_or(2) - 2) * i32::try_from(n).unwrap_or(i32::MAX / 8))
            .sum();
        atoms + 2 + charge
    }

    pub fn mass(&self) -> f64 {
        self.elements().map(|(e, n)| monoisotopic_mass(e).unwrap_or(0.0) * f64::from(n)).sum()
    }
}

/// Hill order: carbon, hydrogen, then the rest by name.
impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let first: &[&str] = if self.count("C") > 0 { &["C", "H"] } else { &[] };
        let rest = self.0.keys().map(String::as_str).filter(|e| !first.contains(e));
        for element in first.iter().copied().chain(rest) {
            match self.count(element) {
                0 => {}
                1 => write!(f, "{element}")?,
                n => write!(f, "{element}{n}")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_hill_order() {
        assert_eq!(Formula::parse("O2 H14C10").unwrap().to_string(), "C10H14O2");
        assert_eq!(Formula::parse("CH3CH2OH").unwrap().to_string(), "C2H6O");
        assert_eq!(Formula::parse("ClH").unwrap().to_string(), "ClH");
        for bad in ["", "c6h6", "C0", "C10H14O2+", "Xx2", "12"] {
            assert!(Formula::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn takes_the_charge_off() {
        for (text, formula, charge) in [
            ("C10H14O2", "C10H14O2", None),
            ("C5H9N2+", "C5H9N2", Some(1)),
            (" C5H14NO⁺ ", "C5H14NO", Some(1)),
            ("[C5H14NO]+", "C5H14NO", Some(1)),
            ("C7H5O2−", "C7H5O2", Some(-1)),
            ("C4H4O4-2", "C4H4O4", Some(-2)),
            ("C4H4O4²⁻", "C4H4O4", Some(-2)),
            ("C4H4O4^2-", "C4H4O4", Some(-2)),
            ("C4H4O4 2-", "C4H4O4", Some(-2)),
            ("[C10H24N2]2+", "C10H24N2", Some(2)),
            ("", "", None),
            ("+", "+", None),
        ] {
            assert_eq!(split_charge(text), (formula.to_owned(), charge), "{text}");
        }
    }

    #[test]
    fn counts_unsaturation() {
        // benzene 4, caffeine 6, camphor 3, ammonium 0
        for (formula, charge, twice) in [("C6H6", 0, 8), ("C8H10N4O2", 0, 12), ("C10H16O", 0, 6), ("NH4", 1, 0)] {
            assert_eq!(Formula::parse(formula).unwrap().unsaturation_doubled(charge), twice, "{formula}");
        }
    }

    #[test]
    fn mass_of_caffeine() {
        // 194.0804 (PubChem, monoisotopic)
        assert!((Formula::parse("C8H10N4O2").unwrap().mass() - 194.080_376).abs() < 1e-5);
    }
}
