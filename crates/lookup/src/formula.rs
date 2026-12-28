//! Formulas the way the database writes them: Hill order, the charge at the end.

use std::collections::BTreeMap;
use std::fmt;

/// Any element is accepted; the database also holds metal complexes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    counts: BTreeMap<String, u32>,
    charge: i32,
}

impl Formula {
    /// Reads `C15H22O3`, `C₁₅H₂₂O₃`, `O3 C15 H22`, `C20H18NO4+`, `C6H5O-2`; `charge` is used if the text states none.
    pub fn parse(text: &str, charge: i32) -> Option<Self> {
        let clean: Vec<char> = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| match c {
                '₀'..='₉' => char::from_digit(c as u32 - '₀' as u32, 10).unwrap_or(c),
                '⁺' | '₊' => '+',
                '⁻' | '₋' | '−' | '–' => '-',
                c => c,
            })
            .collect();
        let mut counts = BTreeMap::new();
        let mut rest = clean.as_slice();
        while let [first, tail @ ..] = rest {
            if !first.is_ascii_uppercase() {
                break;
            }
            let mut element = String::from(*first);
            rest = tail;
            if let [second, tail @ ..] = rest
                && second.is_ascii_lowercase()
            {
                element.push(*second);
                rest = tail;
            }
            let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            let (number, tail) = rest.split_at(digits);
            let count = if digits == 0 { 1 } else { number.iter().collect::<String>().parse().ok()? };
            if count == 0 || count > 9999 {
                return None;
            }
            *counts.entry(element).or_insert(0) += count;
            rest = tail;
        }
        let stated = match rest {
            [] => None,
            [sign @ ('+' | '-'), number @ ..] if number.iter().all(char::is_ascii_digit) => {
                let size = if number.is_empty() { 1 } else { number.iter().collect::<String>().parse::<i32>().ok()? };
                Some(if *sign == '+' { size } else { -size })
            }
            _ => return None,
        };
        (!counts.is_empty()).then(|| Self { counts, charge: stated.unwrap_or(charge) })
    }

    pub fn carbons(&self) -> u32 {
        self.counts.get("C").copied().unwrap_or(0)
    }

    /// The spellings under which the compounds of this formula are stored. nmrshiftdb2 leaves the charge of ions out.
    pub fn stored_as(&self) -> Vec<String> {
        let full = self.to_string();
        if self.charge == 0 { vec![full] } else { vec![full, Self { charge: 0, ..self.clone() }.to_string()] }
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let first: &[&str] = if self.carbons() > 0 { &["C", "H"] } else { &[] };
        let rest = self.counts.keys().map(String::as_str).filter(|e| !first.contains(e));
        for element in first.iter().copied().chain(rest) {
            match self.counts.get(element) {
                None => {}
                Some(1) => f.write_str(element)?,
                Some(n) => write!(f, "{element}{n}")?,
            }
        }
        match self.charge {
            0 => Ok(()),
            1 => f.write_str("+"),
            -1 => f.write_str("-"),
            n => write!(f, "{n:+}"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_the_database_writes() {
        // Right-hand sides as found in the column `formula_normalized`.
        for (typed, charge, stored) in [
            ("C15H22O3", 0, "C15H22O3"),
            (" O3 C15 H22", 0, "C15H22O3"),
            ("C₁₅H₂₂O₃", 0, "C15H22O3"),
            ("C10H10ClN2S", 1, "C10H10ClN2S+"),
            ("C10H10N3O2S+", 0, "C10H10N3O2S+"),
            ("C16H34OsP2⁺2", 0, "C16H34OsP2+2"),
            ("Al+3", 0, "Al+3"),
            ("C2H3O2−", 0, "C2H3O2-"),
        ] {
            assert_eq!(Formula::parse(typed, charge).unwrap().to_string(), stored, "{typed}");
        }
        for bad in ["", "c6h6", "C0H4", "C6H6x", "C6H6+x", "12", "C6H6++", "C99999"] {
            assert!(Formula::parse(bad, 0).is_none(), "{bad}");
        }
    }

    #[test]
    fn ions_are_also_looked_for_without_their_charge() {
        assert_eq!(Formula::parse("C20H18NO4+", 0).unwrap().stored_as(), ["C20H18NO4+", "C20H18NO4"]);
        assert_eq!(Formula::parse("C6H6", 0).unwrap().stored_as(), ["C6H6"]);
    }
}
