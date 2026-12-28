//! Exact masses of ions.

use case_engine::formula::{Formula, monoisotopic_mass};

/// Mass of the electron in u (CODATA 2018).
const ELECTRON: f64 = 0.000_548_579_909_065;

/// Adducts whose metals do not occur in the molecules themselves (AME2020, u).
const METALS: [(&str, f64); 3] = [("Li", 7.016_003_434), ("Na", 22.989_769_282), ("K", 38.963_706_486)];

/// Atoms and charge an ion has more than `molecules` molecules.
#[derive(Debug, Clone, PartialEq)]
struct Ion {
    molecules: f64,
    /// Mass of what was gained minus what was lost, as neutral atoms.
    gained: f64,
    /// Atoms gained, for the formula of the ion.
    parts: Vec<(i32, String)>,
    charge: i32,
}

fn mass_of(part: &str) -> Option<f64> {
    METALS.iter().find(|m| m.0 == part).map(|m| m.1).or_else(|| {
        Some(
            Formula::parse(part)
                .ok()?
                .elements()
                .map(|(e, n)| monoisotopic_mass(e).unwrap_or(0.0) * f64::from(n))
                .sum(),
        )
    })
}

/// `[M+H]+`, `[2M+Na]+`, `[M-H]-`, `[M+2H]2+`, `[M]+•`.
fn parse(text: &str) -> Option<Ion> {
    let text: String =
        text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '−' || c == '–' { '-' } else { c }).collect();
    let (inside, outside) = text.strip_prefix('[')?.split_once(']')?;
    let outside = outside.trim_matches(|c| matches!(c, '•' | '·' | '.'));
    let sign = match outside.chars().last()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let digits = &outside[..outside.len() - 1];
    let charge = sign * if digits.is_empty() { 1 } else { digits.parse::<i32>().ok()? };
    let (molecules, mut rest) = inside.split_once('M')?;
    let molecules = if molecules.is_empty() { 1.0 } else { f64::from(molecules.parse::<u8>().ok()?) };
    let (mut gained, mut parts) = (0.0, Vec::new());
    while !rest.is_empty() {
        let sign = if rest.starts_with('+') {
            1
        } else if rest.starts_with('-') {
            -1
        } else {
            return None;
        };
        let end = rest[1..].find(['+', '-']).map_or(rest.len(), |i| i + 1);
        let part = &rest[1..end];
        let letters = part.trim_start_matches(|c: char| c.is_ascii_digit());
        let times = &part[..part.len() - letters.len()];
        let times = if times.is_empty() { 1 } else { times.parse::<i32>().ok()? };
        gained += f64::from(sign * times) * mass_of(letters)?;
        parts.push((sign * times, letters.to_owned()));
        rest = &rest[end..];
    }
    Some(Ion { molecules, gained, parts, charge })
}

/// Mass-to-charge ratio of an ion of a molecule, with the electrons it lacks taken off.
pub fn ion_mz(formula: &str, ion: &str) -> Option<f64> {
    let ion = parse(ion)?;
    let molecule = Formula::parse(formula).ok()?;
    let mass: f64 = molecule.elements().map(|(e, n)| monoisotopic_mass(e).unwrap_or(0.0) * f64::from(n)).sum();
    let total = ion.molecules * mass + ion.gained - f64::from(ion.charge) * ELECTRON;
    Some(total / f64::from(ion.charge.abs()))
}

/// Formula of the ion with everything it has gained, in the order of the journals: C, H, then alphabetically, metals last.
pub fn ion_formula(formula: &str, ion: &str) -> Option<String> {
    let ion = parse(ion)?;
    let molecule = Formula::parse(formula).ok()?;
    let mut counts: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    let mut metals = Vec::new();
    for (e, n) in molecule.elements() {
        *counts.entry(e.to_owned()).or_default() += i32::try_from(n).ok()? * ion.molecules as i32;
    }
    for (times, part) in &ion.parts {
        if METALS.iter().any(|m| m.0 == part) {
            metals.push((part.clone(), *times));
            continue;
        }
        for (e, n) in Formula::parse(part).ok()?.elements() {
            *counts.entry(e.to_owned()).or_default() += times * i32::try_from(n).ok()?;
        }
    }
    if counts.values().any(|n| *n < 0) {
        return None;
    }
    let first = ["C", "H"].into_iter().filter_map(|e| counts.remove_entry(e)).collect::<Vec<_>>();
    let all = first.into_iter().chain(counts).chain(metals).filter(|(_, n)| *n > 0);
    Some(all.map(|(e, n)| if n == 1 { e } else { format!("{e}{n}") }).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Values printed in the author guidelines and articles named in `docs/dev/output.md`.
    #[test]
    fn printed_examples_come_out() {
        for (formula, ion, printed) in
            [("C13H17NO3", "[M + Na]+", 258.1101), ("C11H14O2", "[M+H]+", 179.1067), ("C18H25NSi", "[M]+•", 283.1751)]
        {
            let mz = ion_mz(formula, ion).unwrap();
            assert!((mz - printed).abs() < 0.000_06, "{formula} {ion}: {mz}");
        }
    }

    #[test]
    fn ions_of_every_kind() {
        let m = 218.130_679_9; // C14H18O2
        let mz = |ion| ion_mz("C14H18O2", ion).unwrap();
        assert!((mz("[M]+") - (m - ELECTRON)).abs() < 1e-5);
        assert!((mz("[M−H]−") - (m - 1.007_825_0 + ELECTRON)).abs() < 1e-5);
        assert!((mz("[M+2H]2+") - (m + 2.0 * 1.007_825_0 - 2.0 * ELECTRON) / 2.0).abs() < 1e-5);
        assert!((mz("[2M+Na]+") - (2.0 * m + 22.989_769_3 - ELECTRON)).abs() < 1e-5);
        assert!(ion_mz("C14H18O2", "M+H").is_none() && ion_mz("C14H18O2", "[M+Xx]+").is_none());
        assert_eq!(ion_formula("C13H17NO3", "[M+Na]+").unwrap(), "C13H17NO3Na");
        assert_eq!(ion_formula("C11H14O2", "[M+H]+").unwrap(), "C11H15O2");
        assert_eq!(ion_formula("C11H14O2", "[M+NH4]+").unwrap(), "C11H18NO2");
    }
}
