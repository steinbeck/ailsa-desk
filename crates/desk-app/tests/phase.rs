//! The automatic phase where the lines leave something open: what the vendor's software stored decides, and without that a person is asked.
//!
//! Needs public data, see `common::testdata`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, session, testdata};
use desk_core::command::Command;
use desk_core::model::{Spectrum, SpectrumKind, Version};
use std::path::{Path, PathBuf};

fn folder(name: &str, experiment: &str) -> Option<PathBuf> {
    Some(testdata(name)?.join(experiment)).filter(|f| f.is_dir())
}

fn open(folder: &Path) -> Session {
    let s = session();
    s.run(Command::DataImport { paths: vec![folder.to_string_lossy().into_owned()] }).unwrap();
    s
}

/// The measurement alone, as if nobody had ever processed it.
fn raw_only(folder: &Path) -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    let to = copy.path().join("1");
    std::fs::create_dir(&to).unwrap();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
        }
    }
    copy
}

fn own(spectrum: &Spectrum) -> Version {
    spectrum.versions.iter().find(|v| v.part == "own").cloned().unwrap()
}

/// Shift and height of the strongest lines of what is shown, 1 ppm apart.
fn lines(s: &Session, spectrum: &Spectrum) -> Vec<(f64, f64)> {
    let (_, loaded) = s.app.loaded(&spectrum.id).unwrap();
    let axis = &loaded.data.axes[0];
    let mut all: Vec<(f64, f64)> =
        loaded.data.block.re.iter().enumerate().map(|(i, v)| (axis.value(i as f64), *v)).collect();
    all.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    let mut found: Vec<(f64, f64)> = Vec::new();
    for (ppm, height) in all {
        if found.iter().all(|f| (f.0 - ppm).abs() > 1.0) {
            found.push((ppm, height));
        }
        if found.len() == 12 {
            break;
        }
    }
    found
}

#[test]
fn an_apt_keeps_the_side_the_vendor_put_it_on() {
    for name in ["exercise-anethole", "exercise-galanthamine"] {
        let Some(folder) = folder(name, "2") else { return };
        let s = open(&folder);
        let apt = s.spectrum(SpectrumKind::Apt);
        let before = lines(&s, &apt);
        s.run(Command::SpectrumAutoPhase { spectrum: apt.id.clone() }).unwrap();
        let apt = s.spectrum(SpectrumKind::Apt);
        assert_eq!((apt.versions[apt.shown as usize].part.as_str(), own(&apt).doubt), ("own", None), "{name}");
        let after = lines(&s, &apt);
        let mut compared = 0;
        for (ppm, height) in &before {
            if let Some(same) = after.iter().find(|l| (l.0 - ppm).abs() < 0.3) {
                assert!(same.1 * height > 0.0, "{name}: {ppm:.1} has changed sides");
                compared += 1;
            }
        }
        assert!(compared >= 8, "{name}: {compared}");
        // without the vendor's spectrum nobody can know, and that is said
        let copy = raw_only(&folder);
        let alone = open(copy.path()).spectrum(SpectrumKind::Apt);
        assert!(own(&alone).doubt.is_some_and(|d| d.en.contains("upside down")), "{name}");
    }
}

#[test]
fn an_uncertain_phase_gives_way_to_that_of_the_vendor() {
    let Some(folder) = folder("exercise-anethole", "5") else { return };
    let s = open(&folder);
    let hsqc = s.spectrum(SpectrumKind::Hsqc);
    s.run(Command::SpectrumAutoPhase { spectrum: hsqc.id.clone() }).unwrap();
    let version = own(&s.spectrum(SpectrumKind::Hsqc));
    let phases: Vec<(f64, f64)> = version.recipe.unwrap().dims.iter().map(|d| (d.phase0, d.phase1)).collect();
    // PHC0 and PHC1 in `proc2s` and `procs`
    for ((p0, p1), (w0, w1)) in phases.iter().zip([(-228.7294, 61.6), (171.1205, 4.228869)]) {
        assert!(((p0 - w0 + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.01 && (p1 - w1).abs() < 0.01, "{phases:?}");
    }
    assert_eq!(version.doubt, None);
}

#[test]
fn an_uncertain_phase_without_a_second_opinion_is_said_until_somebody_has_looked() {
    let Some(folder) = folder("exercise-anethole", "5") else { return };
    let copy = raw_only(&folder);
    let s = open(copy.path());
    let hsqc = s.spectrum(SpectrumKind::Hsqc);
    let version = own(&hsqc);
    assert!(
        version.doubt.as_ref().is_some_and(|d| d.de.contains("unsicher") && d.en.contains("uncertain")),
        "{version:?}"
    );
    s.run(Command::SpectrumAutoPhase { spectrum: hsqc.id.clone() }).unwrap();
    assert!(own(&s.spectrum(SpectrumKind::Hsqc)).doubt.is_some());
    s.run(Command::SpectrumProcess { spectrum: hsqc.id, recipe: version.recipe.unwrap() }).unwrap();
    assert_eq!(own(&s.spectrum(SpectrumKind::Hsqc)).doubt, None);
}

#[test]
fn a_certain_phase_carries_no_doubt() {
    for (name, experiment, kind) in [
        ("exercise-galanthamine", "1", SpectrumKind::Proton),
        ("exercise-galanthamine", "5", SpectrumKind::Hsqc),
        ("exercise-anethole", "4", SpectrumKind::Noesy),
    ] {
        let Some(folder) = folder(name, experiment) else { return };
        let copy = raw_only(&folder);
        assert_eq!(own(&open(copy.path()).spectrum(kind)).doubt, None, "{name}/{experiment}");
    }
}

/// Spectra with a phase of the vendor that belongs to them, and those of which one of the strongest lines is more than 5 degrees
/// away from it in one of its dimensions. They are the misses named in `spectro-dsp/tests/limits.rs`.
const COMPARED: &[(&str, &[&str], &[&str])] = &[
    ("bruker-caffeine-drx700", &["1", "2", "3", "4", "6"], &["4", "6"]),
    ("bruker-sucrose-neo", &["1"], &[]),
    ("bruker-ibuprofen-xwinnmr", &["1", "2", "3", "4"], &[]),
    ("bruker-spirocyclobutane", &["1H", "13C{1H}"], &[]),
    ("bruker-quinoxaline", &["70"], &[]),
    ("nmredata-eugenol", &["1", "2"], &[]),
    ("exercise-anethole", &["1", "2", "4"], &[]),
    ("exercise-galanthamine", &["1", "2", "4", "5"], &["4"]),
    ("bruker-chromene-amx500", &["1", "2", "5"], &["2", "5"]),
    ("bruker-nus-isoflavone", &["70", "71"], &["71"]),
];

#[test]
fn a_phase_away_from_that_of_the_vendor_is_said_and_no_other() {
    let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/example/example-1.zip");
    let sets = COMPARED.iter().filter_map(|(name, all, off)| Some((testdata(name)?, *all, *off)));
    let sets = sets.chain([(example, &["1", "2", "3", "5"][..], &["3"][..])]);
    let mut wrong = Vec::new();
    for (folder, all, off) in sets {
        let s = open(&folder);
        let spectra: Vec<Spectrum> = s.app.state().unwrap().all::<Spectrum>().cloned().collect();
        for name in all {
            let is = |x: &&Spectrum| x.path == *name || x.path.ends_with(&format!("/{name}"));
            let spectrum = spectra.iter().find(is).unwrap_or_else(|| panic!("{name} in {}", folder.display()));
            s.run(Command::SpectrumAutoPhase { spectrum: spectrum.id.clone() }).unwrap();
            let now = s.app.state().unwrap().get::<Spectrum>(&spectrum.id).cloned().unwrap();
            let doubt = own(&now).doubt.map(|d| d.en);
            let said = doubt.as_ref().is_some_and(|d| d.contains("away from that of the vendor's spectrum"));
            if said != off.contains(name) || (doubt.is_some() && !said) {
                wrong.push(format!("{}/{name}: {doubt:?}", folder.display()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_cosy_without_a_common_phase_takes_that_of_the_vendor() {
    let Some(folder) = folder("exercise-galanthamine", "3") else { return };
    let s = open(&folder);
    s.run(Command::SpectrumAutoPhase { spectrum: s.spectrum(SpectrumKind::Cosy).id }).unwrap();
    let version = own(&s.spectrum(SpectrumKind::Cosy));
    let phases: Vec<f64> = version.recipe.unwrap().dims.iter().flat_map(|d| [d.phase0, d.phase1]).collect();
    // as in `proc2s` and `procs`
    assert!(phases.iter().zip([0.0, 0.0, -179.3, -5.2]).all(|(p, w)| (p - w).abs() < 0.06), "{phases:?}");
    assert_eq!(version.doubt, None);
}
