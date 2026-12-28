//! Reading a list of 13C signals that somebody typed or copied from a publication.

use crate::compare::Signal;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What a text was understood to say.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupReading")]
pub struct Reading {
    pub signals: Vec<Signal>,
    /// Parts of the text that are neither a shift nor something that may stand beside one.
    pub unread: Vec<String>,
}

/// Shifts beyond these limits are typing errors.
const LIMITS: std::ops::RangeInclusive<f64> = -100.0..=400.0;

/// Understands `199.95, 163.11 (C), 142.80 (CH)`, one shift per line, decimal commas (`199,95; 163,11`) and lines such as
/// `13C NMR (101 MHz, CDCl3) δ 171.2 (C-1), 128.4 (CH, 2C), 55.3 (OCH3)`.
pub fn read(text: &str) -> Reading {
    // What stands before δ describes the measurement.
    let text = text.rsplit_once('δ').map_or(text, |(_, list)| list);
    let text: String = text.chars().map(|c| if matches!(c, '−' | '–' | '—') { '-' } else { c }).collect();
    let chars: Vec<char> = text.chars().collect();
    let comma = decimal_commas(&chars);
    let mut reading = Reading::default();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if c.is_whitespace() || matches!(c, ',' | ';' | ':' | '=' | '|') || (c == '.' && !digit(&chars, i + 1)) {
            i += 1;
        } else if c == '(' || c == '[' {
            let end = closing(&chars, i);
            let inside: String = chars.get(i + 1..end).unwrap_or_default().iter().collect();
            if let Some(h) = inside.split([',', ';']).find_map(carbon_with)
                && let Some(last) = reading.signals.last_mut()
            {
                last.hydrogens = Some(h);
            }
            i = end + 1;
        } else {
            let start = i;
            while let Some(&c) = chars.get(i) {
                let inside_number = c == ',' && comma && digit(&chars, i + 1) && i > start;
                if c.is_whitespace() || matches!(c, ';' | '(' | '[' | '|') || (c == ',' && !inside_number) {
                    break;
                }
                i += 1;
            }
            let word: String = chars.get(start..i).unwrap_or_default().iter().collect();
            take(&word, comma, &mut reading);
        }
    }
    reading
}

fn take(word: &str, comma: bool, reading: &mut Reading) {
    let plain = word.trim_end_matches(['.', '*', ':']);
    let number = if comma { plain.replace(',', ".") } else { plain.to_owned() };
    let shaped = number.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
        && number.chars().skip(1).all(|c| c.is_ascii_digit() || c == '.');
    if let Some(shift) = number.parse::<f64>().ok().filter(|s| shaped && LIMITS.contains(s)) {
        reading.signals.push(Signal { shift, hydrogens: None });
    } else if let (Some(h), Some(last)) = (carbon_with(plain), reading.signals.last_mut()) {
        last.hydrogens = Some(h);
    } else if !plain.is_empty() && !matches!(plain.to_ascii_lowercase().as_str(), "ppm" | "and" | "und" | "-") {
        reading.unread.push(plain.to_owned());
    }
}

/// Hydrogens stated by `CH2`, `CH₃`, `C`, `Cq`, `2CH`, `2 × CH2`, `OCH3`. Letters for multiplicity are not read: a `d` may
/// mean CH or a coupling with fluorine.
fn carbon_with(word: &str) -> Option<u8> {
    let word: String = word
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '₂' | '²' => '2',
            '₃' | '³' => '3',
            c => c,
        })
        .collect();
    let word = word.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['×', 'x', '*']);
    match word {
        "C" | "Cq" | "qC" | "C=O" => Some(0),
        "CH" | "=CH" => Some(1),
        "CH2" | "=CH2" | "OCH2" | "NCH2" => Some(2),
        "CH3" | "OCH3" | "OMe" | "NCH3" | "NMe" | "Me" | "COCH3" => Some(3),
        _ => None,
    }
}

fn digit(chars: &[char], i: usize) -> bool {
    chars.get(i).is_some_and(char::is_ascii_digit)
}

fn closing(chars: &[char], open: usize) -> usize {
    let mut depth = 0;
    for (i, c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    chars.len()
}

/// Whether `199,95` means one number: no number has a decimal point, and commas stand between digits, followed by one or
/// two digits.
fn decimal_commas(chars: &[char]) -> bool {
    let mut depth = 0_i32;
    let mut commas = false;
    for (i, c) in chars.iter().enumerate() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '.' if depth <= 0 && i > 0 && digit(chars, i - 1) && digit(chars, i + 1) => return false,
            ',' if depth <= 0 && i > 0 && digit(chars, i - 1) && digit(chars, i + 1) => {
                let digits = chars.iter().skip(i + 1).take_while(|c| c.is_ascii_digit()).count();
                let next = chars.get(i + 1 + digits);
                // `171,55,20` is a list.
                if digits > 2 || (next == Some(&',') && digit(chars, i + 2 + digits)) {
                    return false;
                }
                commas = true;
            }
            _ => {}
        }
    }
    commas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shifts(text: &str) -> Vec<f64> {
        read(text).signals.iter().map(|s| s.shift).collect()
    }

    #[test]
    fn lists_as_people_write_them() {
        for text in [
            "199.95 163.11 14.57",
            "199.95, 163.11, 14.57",
            "199.95\n163.11\n14.57\n",
            "199.95;163.11;14.57.",
            "199,95; 163,11; 14,57",
            "199,95, 163,11, 14,57",
            "δ 199.95 (C-1), 163.11 (C-2), and 14.57 ppm",
            "13C NMR (101 MHz, CDCl3) δ = 199.95, 163.11, 14.57.",
            "13C-NMR (101 MHz, CDCl3, 298.0 K): δ 199,95; 163,11; 14,57",
        ] {
            assert_eq!(shifts(text), [199.95, 163.11, 14.57], "{text}");
            assert_eq!(read(text).unread, Vec::<String>::new(), "{text}");
        }
        assert_eq!(shifts("171,55,20"), [171.0, 55.0, 20.0]);
        assert_eq!(shifts("-2.1, 128"), [-2.1, 128.0]);
        assert_eq!(shifts(""), Vec::<f64>::new());
    }

    #[test]
    fn hydrogens_are_read_only_if_stated() {
        let h = |text: &str| read(text).signals.iter().map(|s| s.hydrogens).collect::<Vec<_>>();
        assert_eq!(
            h("199.9 (C), 142.8 (CH), 30.7 (CH2, C-9), 19.7 (CH₃), 128.4 (2 × CH), 55.1 (OCH3), 20.0"),
            [Some(0), Some(1), Some(2), Some(3), Some(1), Some(3), None]
        );
        assert_eq!(h("199.9 C 142.8 CH 30.7 CH2"), [Some(0), Some(1), Some(2)]);
        // Labels of atoms, and a coupling with fluorine.
        assert_eq!(h("171.2 (C-1), 162.3 (d, J = 245.1 Hz), 100.2 (C1')"), [None, None, None]);
    }

    #[test]
    fn what_is_not_understood_is_named() {
        let reading = read("199.95, abc, 128.5-128.9, 1999.5, 20.1x");
        assert_eq!(reading.signals.len(), 1);
        assert_eq!(reading.unread, ["abc", "128.5-128.9", "1999.5", "20.1x"]);
    }
}
