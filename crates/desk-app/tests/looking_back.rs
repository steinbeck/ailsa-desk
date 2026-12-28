//! Earlier steps can be looked at as they were, spectra included, and looking changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::{Bench, difference, empty, example_archive};
use desk_app::rpc::handle;
use desk_core::command::Command;
use desk_core::model::{Actor, SpectrumKind};
use serde_json::{Value, json};

fn after(b: &Bench, step: u64) -> Value {
    b.ask("journal.state", json!({ "after": step }))
}

#[test]
fn every_step_can_be_seen_again_and_nothing_changes() {
    let b = empty();
    let mut seen = vec![b.ask("snapshot", Value::Null)["entities"].clone()];
    let mut keep = || seen.push(b.ask("snapshot", Value::Null)["entities"].clone());
    b.run(Command::DataImport { paths: vec![example_archive().to_string_lossy().into_owned()] });
    keep();
    let carbon = b.spectrum(SpectrumKind::Carbon).id;
    let raw = b.shown(&carbon);
    b.run(Command::SpectrumReference { spectrum: carbon.clone(), dimension: 0, from: 77.0, to: 80.0, linked: false });
    keep();
    let moved = b.shown(&carbon);
    b.run(Command::PeaksPick { spectrum: carbon.clone(), min_snr: 20.0, region: None });
    keep();
    for _ in 0..3 {
        b.app.change(|desk| desk.undo(&Actor::Human)).unwrap();
        keep();
    }
    let steps = b.steps();
    assert_eq!(steps, 6);
    for (step, entities) in (0u64..).zip(&seen) {
        assert_eq!(&after(&b, step), entities, "after step {step}");
    }
    assert_eq!(after(&b, steps), b.ask("snapshot", Value::Null)["entities"]);

    // The import has been taken back; its spectra are still there for whoever looks back.
    assert!(handle(&b.app, "spectrum.data", json!({ "spectrum": carbon })).is_err());
    for (step, then) in [(1, &raw), (2, &moved), (4, &moved), (5, &raw)] {
        let now = b.numbers("spectrum.data", json!({ "spectrum": carbon, "after": step }));
        assert_eq!(now.0["axes"], then.0["axes"], "after step {step}");
        assert!(difference(&now.1, &then.1) == 0.0);
    }
    assert_ne!(raw.0["axes"], moved.0["axes"]);
    assert!(b.ask("spectrum.resolution", json!({ "spectrum": carbon, "after": 1 })).is_array());
    for (method, params) in [("journal.state", json!({ "after": 7 })), ("hints", json!({ "after": 7 }))] {
        let refusal = handle(&b.app, method, params).err().unwrap();
        assert!(refusal.text.en.contains("no step 7"), "{refusal}");
    }
    assert_eq!(b.steps(), steps, "looking back is no step");
}
