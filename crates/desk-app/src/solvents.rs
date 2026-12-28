//! Where solvents have their signals: to recognise them and to reference by them.

use desk_core::model::{Origin, PeakRole, Sample};
use desk_core::text;
use desk_core::text::Text;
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

/// Shifts from Fulmer et al., Organometallics 2010, 29, 2176 (doi:10.1021/om100106e); dioxane, DMF and acetic acid from the usual
/// charts of the makers of deuterated solvents.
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
    solvent("1,4-Dioxane-d8", &["dioxan"], &[(66.66, 0.7)], &[(3.53, 0.03)]),
    solvent(
        "DMF-d7",
        &["dmf", "dimethylformamid"],
        &[(163.15, 0.6), (34.89, 0.7), (29.76, 0.7)],
        &[(8.03, 0.03), (2.92, 0.03), (2.75, 0.03), (3.50, 0.1)],
    ),
    solvent("Acetic acid-d4", &["acetic", "cd3cood"], &[(178.99, 0.3), (20.0, 0.7)], &[(2.04, 0.03), (11.65, 0.3)]),
];

/// Multiplets a deuterated solvent shows in a 13C spectrum: middle, number of lines, coupling to deuterium in Hz.
fn patterns(name: &str) -> &'static [(f64, usize, f64)] {
    match name {
        "CDCl3" => &[(77.16, 3, 32.0)],
        "CD3OD" => &[(49.0, 7, 21.4)],
        "DMSO-d6" => &[(39.52, 7, 21.0)],
        "C6D6" => &[(128.06, 3, 24.3)],
        "Acetone-d6" => &[(29.84, 7, 19.4)],
        "CD3CN" => &[(1.32, 7, 20.6)],
        "CD2Cl2" => &[(53.84, 5, 27.2)],
        "Pyridine-d5" => &[(123.44, 3, 25.0), (135.43, 3, 24.5), (149.84, 3, 27.5)],
        "THF-d8" => &[(67.21, 5, 22.2), (25.31, 5, 20.2)],
        "1,4-Dioxane-d8" => &[(66.66, 5, 21.9)],
        "DMF-d7" => &[(34.89, 7, 21.0), (29.76, 7, 21.1)],
        "Acetic acid-d4" => &[(20.0, 7, 20.0)],
        _ => &[],
    }
}

/// A solvent multiplet found by its even spacing, wherever the axis puts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Multiplet {
    pub middle: f64,
    /// Where it should lie.
    pub usual: f64,
    /// Half the multiplet, and room for the lines of molecules with one hydrogen left.
    pub half_width: f64,
}

/// The solvent of one spectrum with its multiplets in it.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// As the person, the file or this table writes it.
    pub name: Option<String>,
    pub multiplets: Vec<Multiplet>,
}

/// How far from its usual place the multiplet of a solvent nobody named may lie. Only an axis known to belong to a named solvent
/// may be further off.
const UNNAMED: f64 = 1.5;

/// Which solvent a spectrum was measured in. What a person or an AI said of the sample counts. Otherwise a 13C spectrum shows it:
/// parameter files often keep the solvent of an earlier measurement. `in_file` is what the file of the spectrum says, `lines` are
/// shift and height of the lines of a 13C spectrum with its frequency in MHz.
pub fn of(sample: &Sample, in_file: Option<&str>, lines: Option<(&[(f64, f64)], f64)>) -> Found {
    let seen = |name: &str| lines.map_or_else(Vec::new, |(list, mhz)| multiplets(Some(name), list, mhz));
    let decided = sample.solvent_origin.as_ref().is_none_or(Origin::is_decision);
    if let Some(name) = sample.solvent.as_deref().filter(|_| decided) {
        return Found { name: Some(name.to_owned()), multiplets: seen(name) };
    }
    let named: Vec<&str> = in_file.into_iter().chain(sample.solvent.as_deref()).collect();
    let with_lines = |name: &str| Some(seen(name)).filter(|m| !m.is_empty());
    let shown = named.iter().find_map(|name| Some((*name, with_lines(name)?))).or_else(|| {
        let others = SOLVENTS.iter().filter_map(|s| {
            let near: Vec<Multiplet> = with_lines(s.name)?;
            (near.iter().all(|m| (m.middle - m.usual).abs() <= UNNAMED)).then_some((s.name, near))
        });
        // the one with most lines: a septet cannot be there by chance, a triplet can
        others.max_by_key(|(name, _)| patterns(name).iter().map(|p| p.1).max())
    });
    match shown {
        Some((name, multiplets)) => Found { name: Some(name.to_owned()), multiplets },
        None => Found { name: named.first().map(|n| (*n).to_owned()), multiplets: Vec::new() },
    }
}

impl Found {
    /// Name and usual shift if a line of this nucleus is one of the solvent.
    pub fn line(&self, nucleus: Option<&str>, ppm: f64) -> Option<(String, f64)> {
        if nucleus == Some("13C")
            && let Some(m) = self.multiplets.iter().find(|m| (m.middle - ppm).abs() <= m.half_width)
        {
            return self.name.clone().map(|name| (name, m.usual));
        }
        // where the pattern was found elsewhere, its usual place is free for the substance
        solvent_signal(self.name.as_deref(), nucleus, ppm)
            .filter(|(_, at)| !self.multiplets.iter().any(|m| m.usual == *at))
    }

    /// Role and explanation for such a line.
    pub fn mark(&self, nucleus: Option<&str>, ppm: f64) -> Option<(PeakRole, Text)> {
        let (name, at) = self.line(nucleus, ppm)?;
        Some((PeakRole::Solvent, text!("where {} has its signal ({:.2})", "wo {} sein Signal hat ({:.2})"; name, at)))
    }
}

/// Looks for the multiplets of a solvent among the lines (shift, height) of a 13C spectrum. An axis that is a few ppm off does
/// not hide them.
pub fn multiplets(solvent: Option<&str>, lines: &[(f64, f64)], mhz: f64) -> Vec<Multiplet> {
    let Some(solvent) = solvent.and_then(find) else { return Vec::new() };
    if !(mhz.is_finite() && mhz > 0.0) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for &(usual, count, coupling) in patterns(solvent.name) {
        let half = count / 2;
        let spacing = coupling / mhz;
        let at = |ppm: f64| {
            let near = lines.iter().filter(|(x, h)| (x - ppm).abs() <= 1.3 / mhz && *h > 0.0);
            near.map(|l| l.1).fold(0.0, f64::max)
        };
        let best = lines
            .iter()
            .filter(|(x, _)| (x - usual).abs() <= 4.0)
            .filter_map(|&(middle, height)| {
                let arms: Vec<(f64, f64)> =
                    (1..=half).map(|k| (at(middle + k as f64 * spacing), at(middle - k as f64 * spacing))).collect();
                let seen = 1 + arms.iter().map(|(a, b)| usize::from(*a > 0.0) + usize::from(*b > 0.0)).sum::<usize>();
                // even arms, and none higher than the middle by much: 1:1:1 or 1:3:6:7:6:3:1
                let even = arms.first().is_some_and(|(a, b)| {
                    a.min(*b) > 0.5 * a.max(*b) && a.max(*b) < 1.4 * height && a.min(*b) > 0.5 * height
                });
                let enough = if count == 3 { seen == 3 } else { seen + 2 >= count };
                (even && enough).then_some((height, middle))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, middle)) = best {
            found.push(Multiplet { middle, usual, half_width: ((half as f64 * coupling + 3.0) / mhz).max(0.55) });
        }
    }
    found
}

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

    fn sample(solvent: Option<&str>, origin: Option<Origin>) -> Sample {
        Sample {
            solvent: solvent.map(str::to_owned),
            solvent_origin: origin,
            ..desk_core::state::State::default().sample()
        }
    }

    /// Lines of a septet and of a substance beside it.
    fn dmso(middle: f64) -> Vec<(f64, f64)> {
        let septet = [1.0, 3.0, 6.0, 7.0, 6.0, 3.0, 1.0].iter().enumerate();
        let mut lines: Vec<(f64, f64)> = septet.map(|(k, h)| (middle + (k as f64 - 3.0) * 21.0 / 176.0, *h)).collect();
        lines.extend([(155.1, 2.0), (77.1, 3.0), (28.1, 9.0)]);
        lines
    }

    #[test]
    fn what_a_person_says_of_the_solvent_counts_then_the_lines_then_the_file() {
        let lines = dmso(40.1);
        let seen = Some((lines.as_slice(), 176.0));
        let name = |s: &Sample, file, lines| of(s, file, lines).name;
        // the file is wrong
        assert_eq!(name(&sample(None, None), Some("CDCl3"), seen).as_deref(), Some("DMSO-d6"));
        let read = Some(Origin::computed("reader", ""));
        assert_eq!(name(&sample(Some("CDCl3"), read.clone()), Some("CDCl3"), seen).as_deref(), Some("DMSO-d6"));
        // the person is right, or at least in charge
        for origin in [Some(Origin::Human), None] {
            assert_eq!(name(&sample(Some("CD3OD"), origin), Some("CDCl3"), seen).as_deref(), Some("CD3OD"));
        }
        // no lines to go by, as in a 1H spectrum: the file of this spectrum before that of the others
        assert_eq!(name(&sample(Some("CDCl3"), read.clone()), Some("D2O"), None).as_deref(), Some("D2O"));
        assert_eq!(name(&sample(Some("CDCl3"), read), None, None).as_deref(), Some("CDCl3"));
        assert_eq!(name(&sample(None, None), None, Some((&[(77.1, 1.0)], 100.0))), None);
    }

    #[test]
    fn the_lines_of_the_solvent_are_marked_and_its_usual_place_is_free_elsewhere() {
        let lines = dmso(41.6);
        let found = of(&sample(Some("dmso"), Some(Origin::Human)), None, Some((&lines, 176.0)));
        let mark = |ppm| found.mark(Some("13C"), ppm).map(|m| m.0);
        assert_eq!((mark(41.6), mark(41.24), mark(39.5)), (Some(PeakRole::Solvent), Some(PeakRole::Solvent), None));
        assert_eq!(found.mark(Some("1H"), 2.5).map(|m| m.0), Some(PeakRole::Solvent));
    }

    #[test]
    fn a_multiplet_is_found_on_a_shifted_axis() {
        let mhz = 100.6;
        let mut lines: Vec<(f64, f64)> = [1.0, 3.0, 6.0, 7.0, 6.0, 3.0, 1.0]
            .iter()
            .enumerate()
            .map(|(k, h)| (47.05 + (k as f64 - 3.0) * 21.3 / mhz, *h))
            .collect();
        lines.extend([(48.1, 9.0), (31.0, 5.0), (127.0, 8.0)]);
        let found = multiplets(Some("CD3OD"), &lines, mhz);
        assert_eq!(found.len(), 1);
        assert!((found[0].middle - 47.05).abs() < 1e-9 && found[0].usual == 49.0);
        // three signals that happen to lie near each other are no triplet of CDCl3
        assert_eq!(multiplets(Some("CDCl3"), &[(77.5, 5.0), (77.0, 5.0), (76.2, 5.0)], mhz), []);
    }

    #[test]
    fn a_signal_belongs_to_the_solvent_only_where_it_lies() {
        assert_eq!(solvent_signal(Some("CDCl3"), Some("13C"), 76.8).map(|s| s.1), Some(77.16));
        assert_eq!(solvent_signal(Some("CDCl3"), Some("13C"), 75.0), None);
        assert_eq!(solvent_signal(None, Some("13C"), 77.16), None);
    }
}
