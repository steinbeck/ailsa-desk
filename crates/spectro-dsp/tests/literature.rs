//! Coupling constants read from measured 1H spectra against published ones, and against themselves: a coupling has two ends.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod real;

use spectro_dsp::multiplets::{Doubt, Multiplet, MultipletOptions, Remark, analyse};
use spectro_io::Domain;

/// The signal between two positions of the vendor's 1H spectrum.
fn signal(id: &str, (from, to): (f64, f64)) -> Option<Multiplet> {
    let spectrum = real::read(id, "1", Domain::Frequency)?;
    Some(analyse(&spectrum, from, to, &MultipletOptions::default()).unwrap())
}

/// Number of neighbours and coupling constant of each group, largest coupling first.
fn groups(m: &Multiplet) -> Vec<(usize, f64)> {
    // longer names first: `sext` is no singlet, `quint` no quartet
    let names = [("quint", 4), ("sext", 5), ("sept", 6), ("oct", 7), ("nonet", 8), ("d", 1), ("t", 2), ("q", 3)];
    let mut rest = m.pattern.replace(' ', "");
    let mut out = Vec::new();
    for j in &m.couplings {
        let (name, n) = names.into_iter().find(|n| rest.starts_with(n.0)).unwrap_or_else(|| panic!("{m:?}"));
        rest = rest[name.len()..].to_owned();
        out.push((n, *j));
    }
    out
}

/// Whether a multiplet has the published couplings, one for each neighbour, largest first. A triplet is also a pair of slightly
/// different couplings that the lines are too wide to separate; then their mean counts. The limit leaves room for another
/// concentration, solvent or relative.
fn agrees(m: &Multiplet, published: &[f64]) -> bool {
    let mut rest = published;
    groups(m).iter().all(|(n, j)| {
        let Some((these, others)) = rest.split_at_checked(*n) else { return false };
        rest = others;
        (these.iter().sum::<f64>() / *n as f64 - j).abs() <= 0.3
    }) && rest.is_empty()
}

struct Published {
    of: &'static str,
    /// Whose values, and of which compound if it is a close relative.
    from: &'static str,
    id: &'static str,
    signals: &'static [((f64, f64), &'static [f64])],
}

const PUBLISHED: &[Published] = &[
    Published {
        of: "sucrose in water, 600 MHz",
        // H-3 and H-4 lie among other lines there and are not taken from it; see `a_coupling_has_two_ends`
        from: "spin system matrix bmse000119 of GISSMO, doi:10.1021/acs.analchem.7b02884",
        id: "bruker-sucrose-neo",
        signals: &[
            ((5.37, 5.33), &[3.78]),
            ((4.177, 4.133), &[9.05]),
            ((4.01, 3.96), &[9.05, 8.34]),
            ((3.514, 3.47), &[10.09, 3.78]),
        ],
    },
    Published {
        of: "ibuprofen, 500 MHz",
        from: "its N-benzylamide, doi:10.1021/jo400509n: 0.90 d 6.6, 1.55 d 7.2, 1.85 apparent nonet 6.8, 2.45 d 7.0, 3.58 q 7.2",
        id: "bruker-ibuprofen-xwinnmr",
        signals: &[
            ((0.93, 0.87), &[6.6]),
            ((1.53, 1.47), &[7.2]),
            ((1.94, 1.76), &[6.8; 8]),
            ((2.48, 2.42), &[7.0]),
            ((3.76, 3.66), &[7.2; 3]),
        ],
    },
    Published {
        of: "anethole, 400 MHz",
        from: "isoeugenol with the same side chain, doi:10.3390/foods13050720: 6.32 dq 15.7, 1.6; 6.07 dq 15.7, 6.6; 1.86 dd 6.6, 1.6",
        id: "exercise-anethole",
        signals: &[
            ((6.381, 6.291), &[15.7, 1.6, 1.6, 1.6]),
            ((6.131, 6.031), &[15.7, 6.6, 6.6, 6.6]),
            ((1.88, 1.82), &[6.6, 1.6]),
        ],
    },
];

#[test]
fn published_couplings() {
    for set in PUBLISHED {
        for (range, expected) in set.signals {
            let Some(m) = signal(set.id, *range) else { continue };
            assert!(agrees(&m, expected), "{} at {range:?}: not {expected:?} ({}): {m:?}", set.of, set.from);
        }
    }
}

#[test]
fn a_coupling_has_two_ends() {
    type Side = ((f64, f64), usize);
    // two signals of a spectrum, and which of their couplings, largest first, is the common one
    let pairs: &[(&str, Side, Side)] = &[
        // sucrose: H-1 and H-2, H-2 and H-3, H-3 and H-4
        ("bruker-sucrose-neo", ((5.37, 5.33), 0), ((3.514, 3.47), 1)),
        ("bruker-sucrose-neo", ((3.514, 3.47), 0), ((3.718, 3.67), 0)),
        ("bruker-sucrose-neo", ((3.718, 3.67), 1), ((3.427, 3.383), 1)),
        ("bruker-ibuprofen-xwinnmr", ((1.53, 1.47), 0), ((3.76, 3.66), 0)),
        ("exercise-anethole", ((6.381, 6.291), 0), ((6.131, 6.031), 0)),
        ("exercise-anethole", ((6.131, 6.031), 1), ((1.88, 1.82), 0)),
        ("exercise-anethole", ((6.381, 6.291), 1), ((1.88, 1.82), 1)),
        ("exercise-galanthamine", ((6.082, 6.042), 0), ((6.02, 5.98), 0)),
    ];
    for (id, a, b) in pairs {
        let Some((one, other)) = signal(id, a.0).zip(signal(id, b.0)) else { continue };
        let of = |m: &Multiplet, k: usize| *m.couplings.get(k).unwrap_or_else(|| panic!("{id}: {m:?}"));
        let (p, q) = (of(&one, a.1), of(&other, b.1));
        assert!((p - q).abs() <= 0.15, "{id}: {p:.2} and {q:.2} Hz\n{one:?}\n{other:?}");
    }
    // eight neighbours: the CH of ibuprofen lies between two methyl groups and a CH2
    let mean = |j: [f64; 2]| (6.0 * j[0] + 2.0 * j[1]) / 8.0;
    let of = |range| signal("bruker-ibuprofen-xwinnmr", range).map(|m| m.couplings[0]);
    if let (Some(methyl), Some(methylene), Some(middle)) = (of((0.93, 0.87)), of((2.48, 2.42)), of((1.94, 1.76))) {
        assert!((mean([methyl, methylene]) - middle).abs() < 0.05, "{methyl} {methylene} {middle}");
    }
}

/// Limits set too narrow used to give a wrong name without a word: `q 9.5` for this triplet.
#[test]
fn a_stretch_that_cuts_a_signal_says_so() {
    if let Some(m) = signal("bruker-sucrose-neo", (3.722, 3.678)) {
        assert!(matches!(m.doubt, Some(Doubt::Cut { at }) if (at - 3.678).abs() < 0.001), "{m:?}");
    }
    if let Some(m) = signal("bruker-ibuprofen-xwinnmr", (1.895, 1.80)) {
        assert_eq!(m.pattern, "nonet", "{m:?}");
        assert!(matches!(&m.remarks[..], [Remark::Outside { lines }] if lines.len() == 2), "{m:?}");
    }
    if let Some(m) = signal("bruker-ibuprofen-xwinnmr", (3.76, 3.704)) {
        assert!(m.pattern == "m" && m.doubt.is_some(), "two of four lines: {m:?}");
    }
}

/// Six signals of sucrose between 3.4 and 5.4 ppm, all on the foot of the water: their protons are known from the structure.
#[test]
fn protons_on_the_foot_of_the_water() {
    use spectro_dsp::integrals::{Correction, foot, integrate};
    let Some(spectrum) = real::read("bruker-sucrose-neo", "1", Domain::Frequency) else { return };
    let noise = spectro_dsp::noise::series(&spectrum.block.re);
    let signals =
        [(5.365, 5.335, 1.0), (4.17, 4.13, 1.0), (4.005, 3.965, 1.0), (3.625, 3.603, 2.0), (3.51, 3.475, 1.0)];
    let area = |from: f64, to: f64, line: Correction| integrate(&spectrum, from, to, line).unwrap().area;
    let measured = |from: f64, to: f64| area(from, to, foot(&spectrum, from, to, noise).unwrap().unwrap());
    let (one, plain) = (measured(3.425, 3.385), area(3.425, 3.385, Correction::None));
    for (from, to, protons) in signals {
        let (found, without) = (measured(from, to) / one, area(from, to, Correction::None) / plain);
        eprintln!("{from}: {found:.2} protons, {without:.2} without the line, {protons} expected");
        assert!((found / protons - 1.0).abs() < 0.2, "{from}: {found:.2} instead of {protons}");
    }
}
