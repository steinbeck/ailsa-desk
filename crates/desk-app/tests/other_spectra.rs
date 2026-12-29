//! Mass and infrared spectra: single spectra of a run, peaks, formulas, and what is made of them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::{Bench, empty};
use desk_core::command::Command;
use desk_core::model::{ExactMass, Peak, Sample, Spectrum, SpectrumKind};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Made-up spectra of protonated caffeine, see the SOURCE.md beside them.
fn mass() -> Bench {
    open("mzml/made-up-plain/plain.mzML")
}

fn open(sample: &str) -> Bench {
    let b = empty();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data").join(sample);
    b.run(Command::DataImport { paths: vec![path.to_string_lossy().into_owned()] });
    b
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()
}

fn peaks(b: &Bench) -> Vec<Peak> {
    b.app.state().unwrap().all::<Peak>().cloned().collect()
}

#[test]
fn single_spectra_of_a_run_can_be_looked_at() {
    let b = mass();
    let sum = b.spectrum(SpectrumKind::MassSpectrum);
    let scans = b.ask("spectrum.scans", json!({ "spectrum": sum.id }));
    assert_eq!(scans["total"], 6);
    let levels: Vec<_> = scans["scans"].as_array().unwrap().iter().map(|s| s["level"].as_u64().unwrap()).collect();
    assert_eq!(levels, [1, 1, 1, 2, 1, 1]);
    let fragments = &scans["scans"][3];
    assert_eq!(fragments["fragments_of"].as_f64(), Some(195.0877));
    let show = |n: usize| Command::SpectrumShowVersion {
        spectrum: sum.id.clone(),
        part: scans["scans"][n]["part"].as_str().unwrap().to_owned(),
    };
    b.run(show(3));
    let (head, heights) = b.shown(&sum.id);
    assert_eq!(numbers(&head["x"]), [110.0713, 138.0662, 195.0877]);
    assert_eq!(heights, [2.1e4, 9.8e4, 1.2e4]);
    assert_eq!(head["sticks"], true);
    // However many are looked at, they take one entry; the sum stays available.
    b.run(show(0));
    let now = b.get::<Spectrum>(&sum.id);
    assert_eq!(now.versions.len(), sum.versions.len() + 1);
    assert_eq!(now.versions[now.shown as usize].part, "spectrum 1");
    let none = Command::SpectrumShowVersion { spectrum: sum.id.clone(), part: "spectrum 7".into() };
    assert!(b.attempt(none).is_err());
    b.run(Command::SpectrumShowVersion { spectrum: sum.id.clone(), part: sum.versions[0].part.clone() });
}

#[test]
fn peaks_of_a_mass_spectrum_are_its_own_points() {
    let b = mass();
    let spectrum = b.spectrum(SpectrumKind::MassSpectrum);
    let (head, heights) = b.shown(&spectrum.id);
    let x = numbers(&head["x"]);
    b.run(Command::PeaksPick { spectrum: spectrum.id.clone(), min_snr: 50.0, region: None });
    let picked = peaks(&b);
    let near = |mz: f64| picked.iter().find(|p| (p.at[0] - mz).abs() < 0.001);
    // The isotope with 13C is no maximum beside its neighbour in the list, but a peak all the same.
    assert!(near(195.0877).is_some() && near(196.0907).is_some(), "{picked:?}");
    for p in &picked {
        let i = x.iter().position(|v| *v == p.at[0]).expect("a point of the spectrum");
        assert_eq!(p.height as f32, heights[i]);
    }
    let before = picked.len();
    let weak = x.iter().zip(&heights).filter(|(v, _)| **v > 250.0).max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
    let id =
        b.run(Command::PeaksAdd { spectrum: spectrum.id, at: vec![weak.0 + 0.2], snap: true, reach: None }).remove(0);
    assert_eq!(b.get::<Peak>(&id).at[0], *weak.0);
    assert_eq!(peaks(&b).len(), before + 1);
}

#[test]
fn a_mass_gives_formulas_and_a_formula_explains_masses() {
    let b = mass();
    let ask = |ion: &str| b.ask("formula.suggest", json!({ "mz": 195.0877, "ion": ion, "tolerance_ppm": 5.0 }));
    let found = ask("[M+H]+");
    let formulas: Vec<_> =
        found["candidates"].as_array().unwrap().iter().map(|c| c["formula"].as_str().unwrap()).collect();
    assert!(formulas.contains(&"C8H10N4O2"), "{formulas:?}");
    assert_eq!(found["complete"], true);
    let bad =
        desk_app::rpc::handle(&b.app, "formula.suggest", json!({ "mz": 195.0, "ion": "M+X", "tolerance_ppm": 5 }));
    assert_eq!(bad.err().unwrap().code, "invalid");

    let spectrum = b.spectrum(SpectrumKind::MassSpectrum);
    b.run(Command::PeaksAdd { spectrum: spectrum.id, at: vec![195.0877], snap: true, reach: None });
    assert_eq!(b.ask("hints", json!(null))[0]["fits"], Value::Null, "nothing to compare with yet");
    let mass = ExactMass { mz: 195.0877, ion: "[M+H]+".into(), tolerance_ppm: 5.0 };
    b.run(Command::SampleSet {
        formula: Some("C8H10N4O2".into()),
        charge: None,
        solvent: None,
        exact_mass: Some(mass),
    });
    let hint = &b.ask("hints", json!(null))[0];
    assert!(hint["fits"]["en"].as_str().unwrap().starts_with("[M+H]+ of C8H10N4O2, "), "{hint}");
    assert_eq!(b.get::<Sample>(&"sample".into()).exact_mass.unwrap().ion, "[M+H]+");
}

#[test]
fn bands_of_a_transmission_spectrum_point_down() {
    let b = empty();
    // Two bands in 1/cm on a level of 95 %, with a little noise
    let value = |x: f64, n: u32| {
        let band = |at: f64, depth: f64| depth / (1.0 + ((x - at) / 12.0).powi(2));
        95.0 - band(1715.0, 60.0) - band(2950.0, 25.0) + 0.05 * f64::from((n * 7919) % 13) / 13.0
    };
    let mut text = String::from(
        "##TITLE=made up\n##JCAMP-DX=4.24\n##DATA TYPE=INFRARED SPECTRUM\n##XUNITS=1/CM\n##YUNITS=TRANSMITTANCE\n##FIRSTX=4000\n##LASTX=600\n##NPOINTS=1701\n##FIRSTY=95\n##XFACTOR=1\n##YFACTOR=0.0001\n##XYDATA=(X++(Y..Y))\n",
    );
    for n in 0..1701u32 {
        let x = 4000.0 - 2.0 * f64::from(n);
        text.push_str(&format!("{x} {}\n", (value(x, n) * 1e4).round()));
    }
    text.push_str("##END=\n");
    let file = b.folder.path().join("ir.dx");
    std::fs::write(&file, text).unwrap();
    b.run(Command::DataImport { paths: vec![file.to_string_lossy().into_owned()] });
    let spectrum = b.spectrum(SpectrumKind::Infrared);
    b.run(Command::PeaksPick { spectrum: spectrum.id.clone(), min_snr: 20.0, region: None });
    let at: Vec<f64> = peaks(&b).iter().map(|p| p.at[0]).collect();
    assert_eq!(at.len(), 2, "{at:?}");
    assert!((at[0] - 2950.0).abs() < 2.0 && (at[1] - 1715.0).abs() < 2.0, "{at:?}");
    let hints = b.ask("hints", json!(null));
    assert_eq!(hints[1]["fits"]["en"], "where C=O absorbs");
    assert_eq!(hints[0]["fits"], Value::Null, "C–H bands say nothing");
}
