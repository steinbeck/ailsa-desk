//! What an AI hears of each kind of spectrum: the unit it was measured in, as many digits as the measurement carries, and
//! what a person reads beside a marked peak.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::{Bench, empty, example};
use desk_ai::{Call, Tools};
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::picture::{self, Names, PictureWish};
use desk_core::command::Command;
use desk_core::model::{Actor, Id, Spectrum, SpectrumKind};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

fn hears(b: &Bench, tool: &str, input: Value) -> String {
    let ai = Actor::Ai { run: "ai1".into(), model: "test".into() };
    let answer = CaseTools::new(Arc::clone(&b.app), ai, Access::Solve).call(tool, input, &Call::alone());
    assert!(!answer.is_error, "{tool}: {}", answer.text);
    answer.text
}

fn peaks(b: &Bench, spectrum: &Id) -> String {
    hears(b, "peaks.look", json!({ "spectrum": spectrum }))
}

/// The line of a list that begins with this id.
fn line<'t>(text: &'t str, id: &Id) -> &'t str {
    text.lines().find(|l| l.split_whitespace().next() == Some(id.as_str())).unwrap_or_else(|| panic!("{id} in {text}"))
}

fn formula(b: &Bench, formula: &str) {
    b.run(Command::SampleSet { formula: Some(formula.into()), charge: None, solvent: None, exact_mass: None });
}

fn drawn(b: &Bench, spectrum: &Id) -> String {
    let wish = PictureWish { spectrum: spectrum.clone(), names: Names::Ids, ..PictureWish::default() };
    picture::draw(&b.app, &wish).unwrap().drawing.svg
}

/// A made-up curve with bands (position, height), one point per unit from `first` to `last`.
fn curve(b: &Bench, head: &str, [first, last]: [i32; 2], bands: &[(f64, f64)]) -> Spectrum {
    let step = (last - first).signum();
    let count = (last - first).abs() + 1;
    let mut text = format!(
        "##TITLE=made up\n##JCAMP-DX=4.24\n{head}##FIRSTX={first}\n##LASTX={last}\n##NPOINTS={count}\n##XFACTOR=1\n\
         ##YFACTOR=0.0001\n##XYDATA=(X++(Y..Y))\n"
    );
    for n in 0..count {
        let x = f64::from(first + n * step);
        let high: f64 = bands.iter().map(|(at, high)| high / (1.0 + ((x - at) / 12.0).powi(2))).sum();
        let noise = 0.0005 * f64::from((n * 7919) % 13) / 13.0;
        text.push_str(&format!("{x} {}\n", ((high + noise) * 1e4).round()));
    }
    let file = b.folder.path().join("curve.dx");
    std::fs::write(&file, text + "##END=\n").unwrap();
    b.run(Command::DataImport { paths: vec![file.to_string_lossy().into_owned()] });
    b.app.state().unwrap().all::<Spectrum>().next().cloned().unwrap()
}

/// Protonated caffeine: C8H10N4O2 and a proton are 195.0877 by the masses of the isotopes. With two digits a hundred formulas fit.
#[test]
fn a_mass_keeps_its_digits_and_says_which_ion_it_fits() {
    let b = empty();
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data/mzml/made-up-plain/plain.mzML");
    b.run(Command::DataImport { paths: vec![file.to_string_lossy().into_owned()] });
    let spectrum = b.spectrum(SpectrumKind::MassSpectrum).id;
    let add = |at: f64| {
        b.run(Command::PeaksAdd { spectrum: spectrum.clone(), at: vec![at], snap: true, reach: None }).remove(0)
    };
    let (whole, other) = (add(195.0877), add(138.0662));
    let said = peaks(&b, &spectrum);
    assert!(said.lines().next().unwrap().contains("m/z") && !said.contains("ppm"), "{said}");
    assert!(line(&said, &whole).contains("195.0877") && !line(&said, &whole).contains('['), "{said}");
    formula(&b, "C8H10N4O2");
    let said = peaks(&b, &spectrum);
    assert!(line(&said, &whole).contains("[[M+H]+ of C8H10N4O2, "), "{said}");
    assert!(!line(&said, &other).contains("C8H10N4O2"), "{said}");
    let case = hears(&b, "case.look", json!({}));
    assert!(line(&case, &spectrum).contains("m/z 50.8 to 399.8,"), "{case}");
    let run = b.spectrum(SpectrumKind::Unknown);
    assert!(run.axes[0].unit == "s" && line(&case, &run.id).contains(" s,"), "{case}");
    let svg = drawn(&b, &spectrum);
    assert!(svg.contains(&format!("{whole} 195.0877")) && svg.contains(">m/z "), "{svg}");
}

#[test]
fn a_band_is_told_in_wavenumbers_with_what_absorbs_there() {
    let b = empty();
    let head = "##DATA TYPE=INFRARED SPECTRUM\n##XUNITS=1/CM\n##YUNITS=ABSORBANCE\n";
    let spectrum = curve(&b, head, [4000, 600], &[(1715.0, 0.8), (2950.0, 0.4)]);
    assert_eq!(spectrum.kind, SpectrumKind::Infrared);
    let add = |at: f64| {
        b.run(Command::PeaksAdd { spectrum: spectrum.id.clone(), at: vec![at], snap: true, reach: None }).remove(0)
    };
    let (carbonyl, other) = (add(1715.0), add(2950.0));
    let said = peaks(&b, &spectrum.id);
    assert!(said.lines().next().unwrap().contains("cm⁻¹") && !said.contains("ppm"), "{said}");
    assert!(
        line(&said, &carbonyl).contains("  1715  ") && line(&said, &carbonyl).contains("[where C=O absorbs]"),
        "{said}"
    );
    assert!(line(&said, &other).contains("  2950  ") && !line(&said, &other).contains('['), "{said}");
    let case = hears(&b, "case.look", json!({}));
    assert!(line(&case, &spectrum.id).contains("4000 to 600 cm⁻¹"), "{case}");
    let svg = drawn(&b, &spectrum.id);
    assert!(svg.contains(&format!("{carbonyl} 1715<")) && svg.contains("4000 to 600 cm⁻¹"), "{svg}");
}

#[test]
fn a_maximum_in_the_ultraviolet_is_told_in_nanometres() {
    let b = empty();
    let head = "##DATA TYPE=UV/VIS SPECTRUM\n##XUNITS=NANOMETERS\n##YUNITS=ABSORBANCE\n";
    let spectrum = curve(&b, head, [200, 400], &[(254.0, 0.9)]);
    assert_eq!(spectrum.kind, SpectrumKind::UvVis);
    let peak =
        b.run(Command::PeaksAdd { spectrum: spectrum.id.clone(), at: vec![254.0], snap: true, reach: None }).remove(0);
    let said = peaks(&b, &spectrum.id);
    assert!(said.lines().next().unwrap().contains("nm") && !said.contains("ppm"), "{said}");
    assert!(line(&said, &peak).contains("  254.0  "), "{said}");
    let case = hears(&b, "case.look", json!({}));
    assert!(line(&case, &spectrum.id).contains("200.0 to 400.0 nm"), "{case}");
    assert!(drawn(&b, &spectrum.id).contains(&format!("{peak} 254.0<")));
}

/// Lines of a multiplet lie a few thousandths of a ppm apart in a 1H spectrum; 13C shifts are not that sharp.
#[test]
fn shifts_are_told_in_ppm_with_a_third_digit_for_protons() {
    let b = example();
    let add = |kind: SpectrumKind, at: Vec<f64>| {
        let spectrum = b.spectrum(kind).id;
        let peak = b.run(Command::PeaksAdd { spectrum: spectrum.clone(), at, snap: false, reach: None }).remove(0);
        let said = peaks(&b, &spectrum);
        assert!(said.lines().next().unwrap().contains("ppm"), "{said}");
        line(&said, &peak).to_owned()
    };
    assert!(add(SpectrumKind::Proton, vec![7.3164]).contains("  7.316  "));
    assert!(add(SpectrumKind::Carbon, vec![142.8042]).contains("  142.80  "));
    assert!(add(SpectrumKind::Hsqc, vec![142.8042, 7.3164]).contains("  142.80, 7.316  "));
    let case = hears(&b, "case.look", json!({}));
    let hsqc = b.spectrum(SpectrumKind::Hsqc).id;
    assert!(line(&case, &hsqc).contains("13C 1") && line(&case, &hsqc).contains(" ppm x 1H "), "{case}");
}
