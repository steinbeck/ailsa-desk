//! Signals, integrals and what they are assigned to, on the example (nmrXiv S3041; numbers from the evaluation by hand).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Bench, example};
use desk_core::command::Command;
use desk_core::model::{Atom, Hybrid, Id, Peak, PeakRole, Range, Spectrum, SpectrumKind};
use serde_json::json;

fn all<T: desk_core::model::Stored>(b: &Bench) -> Vec<T> {
    b.app.state().unwrap().all::<T>().cloned().collect()
}

fn integrate(b: &Bench, spectrum: &Id, from: f64, to: f64) -> Id {
    b.run(Command::RangesAdd { spectrum: spectrum.clone(), from, to, protons: None }).remove(0)
}

fn atom(b: &Bench, element: &str, hydrogens: &[u8]) -> Id {
    let command = Command::AtomsAdd {
        element: element.into(),
        shift: None,
        hydrogens: hydrogens.to_vec(),
        hybrid: vec![Hybrid::Sp3, Hybrid::Sp2],
        proton_shifts: vec![],
        peak: None,
    };
    b.run(command).remove(0)
}

#[test]
fn what_the_threshold_shows_is_what_is_picked() {
    let b = example();
    let carbon = b.spectrum(SpectrumKind::Carbon);
    let steps = b.steps();
    let seen = b.ask("peaks.preview", json!({ "spectrum": carbon.id, "min_snr": 8.0 }));
    assert_eq!(b.steps(), steps);
    let seen: Vec<Peak> = serde_json::from_value(seen).unwrap();
    b.run(Command::PeaksPick { spectrum: carbon.id.clone(), min_snr: 8.0, region: None });
    let picked = all::<Peak>(&b);
    let key = |p: &Peak| (p.at.clone(), p.role, p.hint.clone());
    assert_eq!(seen.iter().map(key).collect::<Vec<_>>(), picked.iter().map(key).collect::<Vec<_>>());
    assert!(seen.iter().any(|p| p.role == PeakRole::Solvent && p.hint.is_some()));
    let higher = b.ask("peaks.preview", json!({ "spectrum": carbon.id, "min_snr": 60.0 }));
    assert!(higher.as_array().unwrap().len() < seen.len());
}

#[test]
fn a_peak_set_by_hand_lies_where_the_search_finds_it() {
    let b = example();
    let carbon = b.spectrum(SpectrumKind::Carbon);
    let found = b.ask("peaks.preview", json!({ "spectrum": carbon.id, "min_snr": 20.0, "region": [[143.5, 142.0]] }));
    let wanted = found[0]["at"][0].as_f64().unwrap();
    let id = b.run(Command::PeaksAdd { spectrum: carbon.id, at: vec![wanted + 0.05], snap: true }).remove(0);
    let step = (carbon.axes[0].last - carbon.axes[0].first).abs() / (carbon.axes[0].size - 1) as f64;
    assert!((b.get::<Peak>(&id).at[0] - wanted).abs() < 0.1 * step, "{} and {wanted}", b.get::<Peak>(&id).at[0]);
}

#[test]
fn one_integral_sets_the_scale_of_all() {
    let b = example();
    let proton = b.spectrum(SpectrumKind::Proton).id;
    // CH at 7.31, CH at 6.64, two CH3 singlets
    let ranges: Vec<Id> = [(7.345, 7.285), (6.70, 6.58), (1.12, 1.04), (0.965, 0.90)]
        .iter()
        .map(|(from, to)| integrate(&b, &proton, *from, *to))
        .collect();
    assert!(all::<Range>(&b).iter().all(|r| r.protons.is_none()), "no scale, no number");
    let steps = b.steps();
    b.run(Command::RangesCalibrate { range: ranges[2].clone(), protons: 3.0 });
    assert_eq!(b.steps(), steps + 1);
    let count = |i: usize| b.get::<Range>(&ranges[i]).protons.unwrap();
    assert_eq!(count(2), 3.0);
    for (i, wanted) in [(0, 1.0), (1, 1.0), (3, 3.0)] {
        assert!((count(i) - wanted).abs() < 0.12, "{i}: {} instead of {wanted}", count(i));
    }
    // A new one is measured on the same scale: CH3 doublet at 0.856
    let new = integrate(&b, &proton, 0.89, 0.80);
    assert!((b.get::<Range>(&new).protons.unwrap() - 3.0).abs() < 0.3);
    b.app.change(|desk| desk.undo(&desk_core::model::Actor::Human)).unwrap();
    b.app.change(|desk| desk.undo(&desk_core::model::Actor::Human)).unwrap();
    assert!(all::<Range>(&b).iter().all(|r| r.protons.is_none()));
    let refused = b.attempt(Command::RangesCalibrate { range: ranges[0].clone(), protons: 0.0 });
    assert_eq!(refused.unwrap_err().code, "invalid");
}

#[test]
fn another_version_has_other_units() {
    let b = example();
    let proton = b.spectrum(SpectrumKind::Proton);
    b.run(Command::PeaksPick { spectrum: proton.id.clone(), min_snr: 100.0, region: None });
    let (a, c) = (integrate(&b, &proton.id, 6.70, 6.58), integrate(&b, &proton.id, 1.12, 1.04));
    b.run(Command::RangesCalibrate { range: c.clone(), protons: 3.0 });
    let area = |id: &Id| b.get::<Range>(id).area;
    let (ratio, before) = (area(&c) / area(&a), area(&c));
    let highest = |b: &Bench| all::<Peak>(b).iter().map(|p| p.height).fold(0.0, f64::max);
    let height = highest(&b);
    let mut recipe: desk_core::model::Recipe =
        serde_json::from_value(b.ask("spectrum.suggest", json!({ "spectrum": proton.id }))["recipe"].clone()).unwrap();
    recipe.dims[0].window = desk_core::model::Window::Exponential { hz: 6.0 };
    b.run(Command::SpectrumProcess { spectrum: proton.id.clone(), recipe });
    assert!(highest(&b) < 0.7 * height, "broader lines are lower");
    let again = integrate(&b, &proton.id, 1.12, 1.04);
    assert_eq!(area(&again), area(&c), "as if integrated anew");
    assert_ne!(area(&c), before);
    assert!((area(&c) / area(&a) / ratio - 1.0).abs() < 0.05);
    assert_eq!(b.get::<Range>(&c).protons, Some(3.0));
    let (head, values) = b.shown(&proton.id);
    for peak in all::<Peak>(&b) {
        let i = (peak.at[0] - head["axes"][0]["first"].as_f64().unwrap()) / head["axes"][0]["step"].as_f64().unwrap();
        assert_eq!(peak.height as f32, values[i.round() as usize], "at {}", peak.at[0]);
    }
    // Back at the vendor's version everything is as it was.
    b.run(Command::SpectrumShowVersion { spectrum: proton.id.clone(), part: proton.versions[0].part.clone() });
    assert_eq!(area(&c), before);
    assert_eq!(b.get::<Spectrum>(&proton.id).shown, 0);
}

#[test]
fn signals_belong_to_atoms_and_are_released_again() {
    let b = example();
    let (carbon, proton) = (b.spectrum(SpectrumKind::Carbon).id, b.spectrum(SpectrumKind::Proton).id);
    let (ch, quaternary, oxygen) = (atom(&b, "C", &[1]), atom(&b, "C", &[0]), atom(&b, "O", &[0, 1]));
    let peak = b.run(Command::PeaksAdd { spectrum: carbon.clone(), at: vec![142.8], snap: true }).remove(0);
    let assign = |signal: &Id, atoms: &[&Id]| {
        b.attempt(Command::SignalsAssign {
            signal: signal.clone(),
            atoms: atoms.iter().map(|a| (*a).clone()).collect(),
        })
    };
    assign(&peak, &[&ch]).unwrap();
    let place = b.get::<Peak>(&peak).at[0];
    assert_eq!((b.get::<Atom>(&ch).shift, b.get::<Atom>(&ch).peak), (Some(place), Some(peak.clone())));
    // To another carbon: the first one lets go of it.
    assign(&peak, &[&quaternary]).unwrap();
    assert_eq!(b.get::<Atom>(&ch).peak, None);
    assert_eq!(assign(&peak, &[&oxygen]).unwrap_err().code, "invalid");

    let range = integrate(&b, &proton, 7.345, 7.285);
    assign(&range, &[&ch]).unwrap();
    let shifts = b.get::<Atom>(&ch).proton_shifts;
    assert!(shifts.len() == 1 && (shifts[0] - 7.315).abs() < 0.01, "{shifts:?}");
    assert_eq!(b.get::<Range>(&range).atoms, std::slice::from_ref(&ch));
    assert_eq!(assign(&range, &[&quaternary]).unwrap_err().code, "invalid");
    // One proton, one shift: a second signal replaces the first.
    let other = b.run(Command::PeaksAdd { spectrum: proton, at: vec![6.64], snap: true }).remove(0);
    assign(&other, &[&ch]).unwrap();
    let shifts = b.get::<Atom>(&ch).proton_shifts;
    assert!(shifts.len() == 1 && (shifts[0] - 6.64).abs() < 0.02, "{shifts:?}");
    assign(&range, &[]).unwrap();
    assert!(b.get::<Range>(&range).atoms.is_empty());
}
