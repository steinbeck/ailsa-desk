//! Turning knobs shows exactly what applying the settings would give, and changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::{difference, example};
use desk_core::command::Command;
use desk_core::model::{Baseline, Recipe, SourceFiles, Spectrum, SpectrumKind, Window};
use serde_json::json;

fn suggested(b: &bench::Bench, spectrum: &Spectrum) -> Recipe {
    let answer = b.ask("spectrum.suggest", json!({ "spectrum": spectrum.id }));
    serde_json::from_value(answer["recipe"].clone()).unwrap()
}

#[test]
fn what_is_previewed_is_what_one_gets() {
    let b = example();
    for (kind, turned) in [
        (SpectrumKind::Proton, [12.0, 0.0]),
        (SpectrumKind::Carbon, [-40.0, 130.0]),
        (SpectrumKind::Hsqc, [5.0, 110.0]),
    ] {
        let spectrum = b.spectrum(kind);
        let mut recipe = suggested(&b, &spectrum);
        for d in &mut recipe.dims {
            d.window = Window::Exponential { hz: 4.0 };
        }
        // Somebody turns the knob from somewhere else: what was computed for that must not be mistaken for this.
        b.numbers(
            "spectrum.preview",
            json!({ "spectrum": spectrum.id, "recipe": recipe, "want": { "show": "spectrum" } }),
        );
        for d in &mut recipe.dims {
            (d.phase0, d.phase1) = (d.phase0 + turned[0], d.phase1 + turned[1]);
            d.pivot = 0.4;
        }
        let before = b.steps();
        let ask = json!({ "spectrum": spectrum.id, "recipe": recipe, "want": { "show": "spectrum" } });
        let (head, seen) = b.numbers("spectrum.preview", ask);
        assert_eq!(b.steps(), before, "a preview is not a step");
        assert_eq!(b.get::<Spectrum>(&spectrum.id), spectrum);
        b.run(Command::SpectrumProcess { spectrum: spectrum.id.clone(), recipe });
        let (applied, got) = b.shown(&spectrum.id);
        assert_eq!(head["axes"], applied["axes"], "{kind:?}");
        let d = difference(&seen, &got);
        assert!(d < 1e-5, "{kind:?} differs by {d}");
    }
}

#[test]
fn traces_are_lines_of_the_matrix() {
    let b = example();
    let spectrum = b.spectrum(SpectrumKind::Hsqc);
    let answer = b.ask("spectrum.suggest", json!({ "spectrum": spectrum.id }));
    let traces = answer["traces"].as_array().unwrap();
    assert!(traces.len() >= 4, "two lines or more in each direction: {traces:?}");
    let mut recipe: Recipe = serde_json::from_value(answer["recipe"].clone()).unwrap();
    recipe.dims[0].phase0 += 33.0;
    recipe.dims[1].phase1 -= 21.0;
    let ask = |want| json!({ "spectrum": spectrum.id, "recipe": recipe, "want": want });
    let (head, matrix) = b.numbers("spectrum.preview", ask(json!({ "show": "spectrum" })));
    let (lines, values) = b.numbers("spectrum.preview", ask(json!({ "show": "traces", "traces": traces })));
    let axis = |d: usize, name: &str| head["axes"][d][name].as_f64().unwrap();
    let (rows, columns) = (axis(0, "size") as usize, axis(1, "size") as usize);
    let mut at = 0;
    for line in lines["traces"].as_array().unwrap() {
        let along = line["along"].as_u64().unwrap() as usize;
        let place = line["at"].as_f64().unwrap();
        let k = ((place - axis(1 - along, "first")) / axis(1 - along, "step")).round() as usize;
        let wanted: Vec<f32> = if along == 1 {
            matrix[k * columns..(k + 1) * columns].to_vec()
        } else {
            (0..rows).map(|r| matrix[r * columns + k]).collect()
        };
        assert_eq!(line["first"], head["axes"][along]["first"]);
        assert!(difference(&wanted, &values[at..at + wanted.len()]) < 1e-5);
        at += wanted.len();
    }
    assert_eq!(at, values.len());
}

#[test]
fn the_window_shown_is_the_window_used() {
    let b = example();
    let spectrum = b.spectrum(SpectrumKind::Carbon);
    let mut recipe = suggested(&b, &spectrum);
    recipe.dims[0].window = Window::Exponential { hz: 2.0 };
    let want = json!({ "show": "signal", "dimension": 0, "columns": 101 });
    let (head, values) =
        b.numbers("spectrum.preview", json!({ "spectrum": spectrum.id, "recipe": recipe, "want": want }));
    assert_eq!(values.len(), 101 * 5);
    let window = &values[404..];
    let (seconds, delay) = (head["seconds"].as_f64().unwrap(), head["delay"].as_f64().unwrap());
    for c in [10, 50, 90] {
        let t = seconds * c as f64 / 100.0 - delay;
        let wanted = (-std::f64::consts::PI * 2.0 * t).exp();
        assert!((f64::from(window[c]) - wanted).abs() < 2e-3, "{c}: {} instead of {wanted}", window[c]);
    }
    // In the indirect dimension of the HSQC the echo of the strongest proton is seen from its first increment on.
    let spectrum = b.spectrum(SpectrumKind::Hsqc);
    let recipe = suggested(&b, &spectrum);
    let want = json!({ "show": "signal", "dimension": 0, "columns": 64 });
    let (_, values) = b.numbers("spectrum.preview", json!({ "spectrum": spectrum.id, "recipe": recipe, "want": want }));
    assert!(values[1] > 0.5, "the first increment is among the largest: {}", values[1]);
}

#[test]
fn originals_stay_and_come_back() {
    let b = example();
    let carbon = b.spectrum(SpectrumKind::Carbon);
    let files = b.get::<SourceFiles>(&carbon.source);
    let (_, first) = b.shown(&carbon.id);
    let mut recipe = suggested(&b, &carbon);
    recipe.baseline = Baseline::Smooth { stiffness: 1e5 };
    recipe.dims[0].phase0 += 90.0;
    b.run(Command::SpectrumProcess { spectrum: carbon.id.clone(), recipe });
    b.run(Command::SpectrumReference {
        spectrum: carbon.id.clone(),
        dimension: 0,
        from: 77.0,
        to: 77.16,
        linked: true,
    });
    assert_ne!(b.shown(&carbon.id).1, first, "the spectrum was changed");
    // The files in the project are the ones that were read, bit by bit.
    assert_eq!(b.get::<SourceFiles>(&carbon.source), files);
    let archive = spectro_io::source::open(&bench::example_archive()).unwrap();
    for file in &files.files {
        let kept = b.app.with_desk(|desk| Ok(desk.store().file(&file.sha256)?)).unwrap();
        assert_eq!(kept, archive.read(&file.path).unwrap(), "{}", file.path);
    }
    let part = carbon.versions[carbon.shown as usize].part.clone();
    b.run(Command::SpectrumShowVersion { spectrum: carbon.id.clone(), part });
    assert_eq!(b.shown(&carbon.id).1, first);
}

#[test]
fn the_real_resolution_is_that_of_the_acquisition() {
    let b = example();
    // From acqus and acqu2s of the example: TD 128 in F1, SW 222.3 ppm at 75.47 MHz; TD 4096 (real points), SW 10 ppm
    let hmbc = b.ask("spectrum.resolution", json!({ "spectrum": b.spectrum(SpectrumKind::Hmbc).id }));
    let (carbon, proton) = (&hmbc[0], &hmbc[1]);
    assert_eq!((carbon["nucleus"].as_str(), carbon["points"].as_f64()), (Some("13C"), Some(128.0)));
    assert!((carbon["ppm"].as_f64().unwrap() - 1.737).abs() < 0.01, "{carbon}");
    assert!(carbon["drawn_ppm"].as_f64().unwrap() < 0.6 * carbon["ppm"].as_f64().unwrap(), "{carbon}");
    assert!(proton["ppm"].as_f64().unwrap() < 0.01, "{proton}");
    // Echo and antiecho: two rows for each point
    let hsqc = b.ask("spectrum.resolution", json!({ "spectrum": b.spectrum(SpectrumKind::Hsqc).id }));
    assert_eq!(hsqc[0]["points"].as_f64(), Some(64.0));
}

#[test]
fn noise_alone_can_be_processed_by_hand() {
    // Raw data without a signal: no phase can be found, which must not take the settings away.
    let b = bench::empty();
    let mut fid = String::from(
        "##TITLE=nothing\n##JCAMP-DX=5.00\n##DATA TYPE=NMR FID\n##DATA CLASS=NTUPLES\n##.OBSERVE FREQUENCY=300.13\n##.OBSERVE NUCLEUS=^1H\n##NTUPLES=NMR FID\n##VAR_NAME=TIME, FID/REAL, FID/IMAG, PAGE NUMBER\n##SYMBOL=X, R, I, N\n##VAR_TYPE=INDEPENDENT, DEPENDENT, DEPENDENT, PAGE\n##VAR_FORM=AFFN, AFFN, AFFN, AFFN\n##VAR_DIM=1024, 1024, 1024, 2\n##UNITS=SECONDS, ARBITRARY UNITS, ARBITRARY UNITS,\n##FIRST=0, 0, 0, 1\n##LAST=0.3410, 0, 0, 2\n##MIN=0, -100, -100, 1\n##MAX=0.3410, 100, 100, 2\n##FACTOR=0.000333333, 1, 1, 1\n",
    );
    let mut state = 1u32;
    let mut noise = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        i64::from(state >> 24) - 128
    };
    for (page, name) in [(1, "R"), (2, "I")] {
        fid.push_str(&format!("##PAGE=N={page}\n##DATA TABLE=(X++({name}..{name})), XYDATA\n"));
        for n in (0..1024).step_by(8) {
            let row: Vec<String> = (0..8).map(|_| noise().to_string()).collect();
            fid.push_str(&format!("{n} {}\n", row.join(" ")));
        }
    }
    fid.push_str("##END NTUPLES=NMR FID\n##END=\n");
    let file = b.folder.path().join("nothing.dx");
    std::fs::write(&file, fid).unwrap();
    b.run(Command::DataImport { paths: vec![file.to_string_lossy().into_owned()] });
    let state = b.app.state().unwrap();
    let spectrum = state.all::<Spectrum>().next().unwrap().clone();
    assert!(spectrum.versions.iter().any(|v| v.recipe.is_some()), "{:?}", spectrum.remarks);
    assert!(spectrum.remarks.iter().any(|r| r.contains("not phased")), "{:?}", spectrum.remarks);
    assert_eq!(suggested(&b, &spectrum).dims[0].phase0, 0.0);
}
