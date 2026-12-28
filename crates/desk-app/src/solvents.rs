//! Where solvents have their signals: to recognise them and to reference by them.

use serde::Serialize;
use ts_rs::TS;

/// Shift and half the width of the pattern, in ppm.
type Signals = &'static [(f64, f64)];

struct Solvent {
    name: &'static str,
    /// What the name in a file may contain, small letters and digits only.
    known_as: &'static [&'static str],
    carbon: Signals,
    /// Rest of the undeuterated solvent, then water in it.
    proton: Signals,
}

const fn solvent(name: &'static str, known_as: &'static [&'static str], carbon: Signals, proton: Signals) -> Solvent {
    Solvent { name, known_as, carbon, proton }
}

/// Shifts from Fulmer et al., Organometallics 2010, 29, 2176 (doi:10.1021/om100106e).
const SOLVENTS: &[Solvent] = &[
    solvent("CDCl3", &["cdcl3", "chloroform"], &[(77.16, 0.7)], &[(7.26, 0.02)]),
    solvent("CD3OD", &["cd3od", "meod", "methanol"], &[(49.0, 0.7)], &[(3.31, 0.03), (4.87, 0.15)]),
    solvent("DMSO-d6", &["dmso"], &[(39.52, 0.8)], &[(2.50, 0.03), (3.33, 0.1)]),
    solvent("C6D6", &["c6d6", "benzene"], &[(128.06, 0.5)], &[(7.16, 0.02)]),
    solvent("Acetone-d6", &["acetone"], &[(29.84, 0.8), (206.26, 0.3)], &[(2.05, 0.03), (2.84, 0.05)]),
    solvent("CD3CN", &["cd3cn", "acetonitrile"], &[(1.32, 0.8), (118.26, 0.3)], &[(1.94, 0.03), (2.13, 0.05)]),
    solvent("CD2Cl2", &["cd2cl2", "dichloromethane", "methylene"], &[(53.84, 0.8)], &[(5.32, 0.03)]),
    solvent(
        "Pyridine-d5",
        &["pyr", "c5d5n"],
        &[(123.44, 0.5), (135.43, 0.5), (149.84, 0.5)],
        &[(7.19, 0.04), (7.55, 0.04), (8.71, 0.04)],
    ),
    solvent("D2O", &["d2o", "water"], &[], &[(4.79, 0.12)]),
    solvent("THF-d8", &["thf"], &[(67.21, 0.7), (25.31, 0.7)], &[(3.58, 0.04), (1.72, 0.04)]),
    solvent(
        "Toluene-d8",
        &["toluene"],
        &[(20.43, 0.7), (137.48, 0.5), (128.87, 0.5), (127.96, 0.5), (125.13, 0.5)],
        &[(2.08, 0.03)],
    ),
];

fn find(name: &str) -> Option<&'static Solvent> {
    let plain: String = name.to_ascii_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    SOLVENTS.iter().find(|s| s.known_as.iter().any(|n| plain.contains(n)))
}

fn signals(solvent: &Solvent, nucleus: &str) -> Signals {
    match nucleus {
        "13C" => solvent.carbon,
        "1H" => solvent.proton,
        _ => &[],
    }
}

/// The solvent signal a shift may belong to.
pub fn solvent_signal(solvent: Option<&str>, nucleus: Option<&str>, ppm: f64) -> Option<(String, f64)> {
    let name = solvent?;
    let list = signals(find(name)?, nucleus?);
    list.iter().find(|(at, half)| (ppm - at).abs() <= *half).map(|(at, _)| (name.to_owned(), *at))
}

/// A signal whose shift is known.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct KnownSignal {
    /// `CDCl3`, or `TMS`.
    pub of: String,
    pub ppm: f64,
}

/// Signals a spectrum of this nucleus can be referenced by: those of the solvent of the sample first, then TMS, then the
/// other solvents. Water is left out, because its shift depends on concentration and temperature.
pub fn references(solvent: Option<&str>, nucleus: &str) -> Vec<KnownSignal> {
    let own = solvent.and_then(find);
    let of = |s: &Solvent| -> Vec<KnownSignal> {
        let water = nucleus == "1H" && s.proton.len() > 1 && !matches!(s.name, "Pyridine-d5" | "THF-d8");
        let list = signals(s, nucleus);
        let list = if water { list.get(..1).unwrap_or(list) } else { list };
        list.iter().map(|(ppm, _)| KnownSignal { of: s.name.to_owned(), ppm: *ppm }).collect()
    };
    let mut found: Vec<KnownSignal> = own.map(of).unwrap_or_default();
    if matches!(nucleus, "1H" | "13C") {
        found.push(KnownSignal { of: "TMS".into(), ppm: 0.0 });
    }
    found.extend(SOLVENTS.iter().filter(|s| own.is_none_or(|o| o.name != s.name)).flat_map(of));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_solvent_of_the_sample_comes_first() {
        let list = references(Some("Methanol-d4"), "1H");
        assert_eq!(list.first(), Some(&KnownSignal { of: "CD3OD".into(), ppm: 3.31 }));
        assert_eq!(list.get(1).map(|k| k.of.as_str()), Some("TMS"));
        assert!(list.iter().all(|k| k.ppm != 4.87), "water is no reference");
        assert_eq!(references(None, "15N"), []);
    }

    #[test]
    fn a_signal_belongs_to_the_solvent_only_where_it_lies() {
        assert_eq!(solvent_signal(Some("CDCl3"), Some("13C"), 76.8).map(|s| s.1), Some(77.16));
        assert_eq!(solvent_signal(Some("CDCl3"), Some("13C"), 75.0), None);
        assert_eq!(solvent_signal(None, Some("13C"), 77.16), None);
    }
}
