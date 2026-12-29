//! Proposals for atoms against published assignments: 13C recorded as APT, the solvent wrong in the file of one spectrum.
//!
//! Needs `exercise-anethole`, `exercise-galanthamine` and `bruker-caffeine-drx700` of `testdata/manifest.json` below
//! `$AILSA_DESK_TESTDATA/full`; what is missing is skipped with a note. The assignments are those published with the spectra (nmrXiv
//! P22, samples S576 and S578, CC BY 4.0) and, for caffeine, the hydrogens of its structure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, session};
use desk_core::command::Command;
use desk_core::model::{Atom, Peak, PeakRole, SpectrumKind};
use std::path::PathBuf;

/// Shift, hydrogens, carbons with this signal.
type Published = &'static [(f64, u8, usize)];

const ANETHOLE: Published = &[
    (158.56, 0, 1),
    (130.80, 0, 1),
    (130.32, 1, 1),
    (126.85, 1, 2),
    (123.44, 1, 1),
    (113.88, 1, 2),
    (55.23, 3, 1),
    (18.38, 3, 1),
];

const GALANTHAMINE: Published = &[
    (145.99, 0, 1),
    (144.27, 0, 1),
    (133.22, 0, 1),
    (129.61, 0, 1),
    (127.77, 1, 1),
    (127.05, 1, 1),
    (122.21, 1, 1),
    (111.36, 1, 1),
    (88.92, 1, 1),
    (62.28, 1, 1),
    (60.85, 2, 1),
    (56.09, 3, 1),
    (54.04, 2, 1),
    (48.41, 0, 1),
    (42.35, 3, 1),
    (34.04, 2, 1),
    (30.12, 2, 1),
];

/// A session with these experiments of a data set, or none if the data are not here.
fn opened(name: &str, experiments: &[u32], formula: &str, solvent: Option<&str>) -> Option<Session> {
    let folder = std::env::var_os("AILSA_DESK_TESTDATA").map(|d| PathBuf::from(d).join("full").join(name));
    let Some(folder) = folder.filter(|f| f.is_dir()) else {
        eprintln!("skipped: {name} is missing");
        return None;
    };
    let s = session();
    let paths = experiments.iter().map(|n| folder.join(n.to_string()).to_string_lossy().into_owned()).collect();
    s.run(Command::DataImport { paths }).unwrap();
    let solvent = solvent.map(str::to_owned);
    s.run(Command::SampleSet { formula: Some(formula.into()), charge: None, solvent, exact_mass: None }).unwrap();
    Some(s)
}

/// Every published carbon is there; its number of hydrogens is the published one or left open with it among the possible ones.
fn compare(s: &Session, published: Published, may_be_open: usize) {
    s.run(Command::AtomsPropose {}).unwrap();
    let state = s.app.state().unwrap();
    let atoms: Vec<Atom> = state.all::<Atom>().filter(|a| a.element == "C").cloned().collect();
    let said: Vec<String> =
        atoms.iter().map(|a| format!("{:?} {:?} {}", a.shift, a.hydrogens.allowed, a.hydrogens.basis.en)).collect();
    let mut open = 0;
    for (shift, hydrogens, count) in published {
        let here: Vec<&Atom> = atoms.iter().filter(|a| a.shift.is_some_and(|s| (s - shift).abs() < 0.15)).collect();
        assert_eq!(here.len(), *count, "{shift}: {said:#?}");
        for a in here {
            assert!(a.hydrogens.allowed.contains(hydrogens), "{shift} is not {hydrogens}: {said:#?}");
            open += usize::from(a.hydrogens.is_open());
        }
    }
    assert_eq!(atoms.len(), published.iter().map(|p| p.2).sum::<usize>(), "{said:#?}");
    assert!(open <= may_be_open, "{open} open: {said:#?}");
}

#[test]
fn anethole_with_the_wrong_solvent_in_the_file_of_the_apt() {
    // as the files are: the lines of the APT tell its solvent
    if let Some(s) = opened("exercise-anethole", &[1, 2, 3, 5, 6], "C10H12O", None) {
        compare(&s, ANETHOLE, 0);
    }
    // the person says it
    if let Some(s) = opened("exercise-anethole", &[1, 2, 3, 5, 6], "C10H12O", Some("CDCl3")) {
        compare(&s, ANETHOLE, 0);
    }
}

#[test]
fn galanthamine_from_apt_and_edited_hsqc() {
    if let Some(s) = opened("exercise-galanthamine", &[1, 2, 3, 5, 6], "C17H21NO3", None) {
        compare(&s, GALANTHAMINE, 0);
    }
}

/// The 13C file says CDCl3; the septet at 40.1 is that of DMSO.
#[test]
fn caffeine_keeps_its_carbons_when_the_person_names_the_solvent() {
    for (solvent, when) in [(Some("DMSO-d6"), "before"), (None, "never"), (Some("DMSO-d6"), "after picking")] {
        let early = solvent.filter(|_| when == "before");
        let Some(s) = opened("bruker-caffeine-drx700", &[1, 2, 5, 6], "C8H10N4O2", early) else { return };
        let carbon = s.spectrum(SpectrumKind::Carbon).id;
        s.run(Command::PeaksPick { spectrum: carbon.clone(), min_snr: 8.0, region: None }).unwrap();
        if when == "after picking" {
            let solvent = solvent.map(str::to_owned);
            s.run(Command::SampleSet { formula: None, charge: None, solvent, exact_mass: None }).unwrap();
        }
        s.run(Command::AtomsPropose {}).unwrap();
        let state = s.app.state().unwrap();
        let shifts: Vec<f64> = state.all::<Atom>().filter(|a| a.element == "C").filter_map(|a| a.shift).collect();
        for wanted in [155.1, 151.6, 148.6, 143.3, 107.1, 33.8, 30.0, 28.1] {
            assert!(shifts.iter().any(|s| (s - wanted).abs() < 0.8), "{when}: {wanted} is missing in {shifts:?}");
        }
        let near = |p: &&Peak| p.spectrum == carbon && (39.0..41.2).contains(&p.at[0]) && p.snr.unwrap_or(0.0) > 30.0;
        let signals = state.all::<Peak>().filter(near).filter(|p| p.role == PeakRole::Signal).count();
        assert_eq!(signals, 0, "{when}: lines of the solvent are called signals");
    }
}

/// What the evidence says about the direction of a line is what the picture shows.
#[test]
fn the_direction_in_an_apt_is_that_of_the_picture() {
    let Some(s) = opened("exercise-galanthamine", &[1, 2, 3, 5, 6], "C17H21NO3", None) else { return };
    s.run(Command::AtomsPropose {}).unwrap();
    let state = s.app.state().unwrap();
    let mut seen = 0;
    for atom in state.all::<Atom>() {
        let Some(peak) = atom.peak.as_ref().and_then(|p| state.get::<Peak>(p)) else { continue };
        let basis = &atom.hydrogens.basis;
        let (up, down) = (basis.en.contains("points up in APT"), basis.en.contains("points down in APT"));
        assert!(up != down, "{basis:?}");
        assert_eq!(up, peak.height > 0.0, "{:.2}: {basis:?}", peak.at[0]);
        assert_eq!(up, basis.de.contains("zeigt im APT nach oben"), "{basis:?}");
        seen += 1;
    }
    assert_eq!(seen, 17);
}
