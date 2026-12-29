//! What a person removed from the example, against an AI that searches and proposes again: through its tools, and once through a
//! whole run with a stand-in for the model.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../desk-app/tests/common/mod.rs"]
mod common;

use common::{Session, session};
use desk_ai::{Call, ToolOutput, Tools};
use desk_ai_check::service::{Options, Reply, Service};
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::rpc::{Reply as Answer, handle};
use desk_core::command::Command;
use desk_core::model::{Actor, AiRun, AiState, Atom, Id, Link, LinkKind, Peak, Range, SpectrumKind};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Calls a tool as an AI that has heard of everything so far.
fn call(s: &Session, name: &str, input: Value) -> ToolOutput {
    let told = |desk: &mut desk_core::desk::Desk| {
        let step = desk.journal().last_step();
        desk.guard().saw("ai1", step);
        Ok(())
    };
    s.app.with_desk(told).unwrap();
    let ai = Actor::Ai { run: "ai1".into(), model: "test".into() };
    CaseTools::new(Arc::clone(&s.app), ai, Access::Solve).call(name, input, &Call::alone())
}

fn done(s: &Session, name: &str, input: Value) -> String {
    let out = call(s, name, input);
    assert!(!out.is_error, "{name}: {}", out.text);
    out.text
}

fn peak(s: &Session, kind: SpectrumKind, at: &[f64]) -> Option<Peak> {
    let spectrum = s.spectrum(kind).id;
    let near = |p: &Peak| p.at.iter().zip(at).all(|(a, b)| (a - b).abs() < 0.06);
    s.app.state().unwrap().all::<Peak>().find(|p| p.spectrum == spectrum && near(p)).cloned()
}

fn pick(s: &Session) -> Value {
    json!({ "spectrum": s.spectrum(SpectrumKind::Carbon).id, "min_snr": 8.0, "region": null, "why": "x" })
}

fn atom_at(s: &Session, shift: f64) -> Option<Atom> {
    let near = |a: &&Atom| a.shift.is_some_and(|x| (x - shift).abs() < 0.06);
    s.app.state().unwrap().all::<Atom>().find(near).cloned()
}

#[test]
fn a_signal_a_person_removed_is_not_picked_again() {
    let s = session();
    s.import();
    done(&s, "peaks.pick", pick(&s));
    let there = || peak(&s, SpectrumKind::Carbon, &[107.20]);
    let all = || s.app.state().unwrap().all::<Peak>().count();
    let before = all();
    s.run(Command::PeaksRemove { peaks: vec![there().unwrap().id] }).unwrap();
    let said = done(&s, "peaks.pick", pick(&s));
    assert!(there().is_none() && all() == before - 1, "{said}");
    assert!(said.contains("1 of these left out, because a person removed them before: 13C 107.20"), "{said}");
    // One by one it is refused, on the top of the line as well as beside it.
    let spectrum = s.spectrum(SpectrumKind::Carbon).id;
    for snap in [true, false] {
        let input = json!({ "spectrum": spectrum, "at": [107.202], "snap": snap, "reach": null, "why": "x" });
        let refused = call(&s, "peaks.add", input);
        assert!(refused.is_error && refused.text.contains("The user decided this"), "{}", refused.text);
    }
    let other = peak(&s, SpectrumKind::Carbon, &[142.80]).unwrap().id;
    let moved = call(&s, "peaks.move", json!({ "peak": other, "at": [107.20], "why": "x" }));
    assert!(moved.is_error, "{}", moved.text);
    // A new reference moves the spectrum, not the decision.
    let reference = |from: f64, to: f64| Command::SpectrumReference {
        spectrum: spectrum.clone(),
        dimension: 0,
        from,
        to,
        linked: false,
    };
    s.run(reference(77.0, 78.5)).unwrap();
    let said = done(&s, "peaks.pick", pick(&s));
    assert!(said.contains("13C 108.70") && all() == before - 1, "{said}");
    s.run(reference(78.5, 77.0)).unwrap();
    // A person who searches again brings it back, and then the AI may replace it as before.
    s.run(Command::PeaksPick { spectrum: spectrum.clone(), min_snr: 8.0, region: None }).unwrap();
    assert!(there().is_some());
    let said = done(&s, "peaks.pick", pick(&s));
    assert!(there().is_some() && !said.contains("left out"), "{said}");
}

#[test]
fn a_removal_taken_back_no_longer_counts() {
    let s = session();
    s.import();
    done(&s, "peaks.pick", pick(&s));
    let there = || peak(&s, SpectrumKind::Carbon, &[107.20]);
    s.run(Command::PeaksRemove { peaks: vec![there().unwrap().id] }).unwrap();
    s.app.with_desk(|desk| desk.undo(&Actor::Human)).unwrap();
    assert!(!done(&s, "peaks.pick", pick(&s)).contains("left out") && there().is_some());
    // Removed, taken back and removed after all.
    s.run(Command::PeaksRemove { peaks: vec![there().unwrap().id] }).unwrap();
    s.app.with_desk(|desk| desk.undo(&Actor::Human)).unwrap();
    s.app.with_desk(|desk| desk.redo(&Actor::Human)).unwrap();
    assert!(done(&s, "peaks.pick", pick(&s)).contains("left out") && there().is_none());
}

#[test]
fn atoms_and_correlations_a_person_removed_are_not_proposed_again() {
    let s = session();
    s.work_through();
    let hmbc = s.spectrum(SpectrumKind::Hmbc).id;
    let links = || {
        let all = s.app.state().unwrap();
        all.all::<Link>().filter(|l| l.kind == LinkKind::Hmbc).cloned().collect::<Vec<_>>()
    };
    let propose = json!({ "spectrum": hmbc, "tolerance_indirect": 0.0, "tolerance_proton": 0.0 });
    // One correlation is removed itself, another one with its cross-peak.
    let (c, h) = (s.atom(57.93).id, s.atom(19.70).id);
    let one = links().into_iter().find(|l| l.a == [c.clone()] && l.b == [h.clone()]).unwrap();
    let two = links().into_iter().find(|l| l.a == [s.atom(199.95).id] && l.peak.is_some() && l.id != one.id).unwrap();
    let before = links().len();
    s.run(Command::LinksRemove { links: vec![one.id.clone()] }).unwrap();
    s.run(Command::PeaksRemove { peaks: vec![two.peak.clone().unwrap()] }).unwrap();
    assert_eq!(links().len(), before - 2);
    let said = done(&s, "links.propose", propose.clone());
    assert!(said.contains("2 of these left out") && said.contains("HMBC"), "{said}");
    let again = |gone: &Link| links().iter().any(|l| l.a == gone.a && l.b == gone.b);
    assert!(!again(&one) && !again(&two) && links().len() == before - 2, "{} of {before}: {said}", links().len());

    let gone = s.atom(30.73);
    s.run(Command::AtomsRemove { atoms: vec![gone.id.clone()] }).unwrap();
    let count = s.app.state().unwrap().all::<Atom>().filter(|a| a.element == "C").count();
    let said = done(&s, "atoms.propose", json!({}));
    assert!(atom_at(&s, 30.73).is_none(), "{said}");
    assert!(said.contains("1 of these left out") && said.contains("C at 30.7"), "{said}");
    let state = s.app.state().unwrap();
    assert_eq!(state.all::<Atom>().filter(|a| a.element == "C" && a.shift.is_some()).count(), count, "{said}");
    // Nothing points at what is not there, and nobody is one of several alone.
    let known: Vec<&Id> = state.all::<Atom>().map(|a| &a.id).collect();
    assert!(state.all::<Link>().all(|l| l.a.iter().chain(&l.b).all(|id| known.contains(&id))));
    let add = json!({ "element": "C", "shift": 30.75, "hydrogens": [2], "hybrid": ["sp3"], "proton_shifts": [], "peak": null, "why": "x" });
    let refused = call(&s, "atoms.add", add);
    assert!(refused.is_error && refused.text.contains("The user decided this"), "{}", refused.text);
}

/// An integral has no place but its stretch: another one that covers half of it, or lies in it, is the same again.
#[test]
fn an_integral_a_person_removed_does_not_come_back() {
    let s = session();
    s.import();
    let proton = s.spectrum(SpectrumKind::Proton).id;
    let detect = json!({ "spectrum": proton, "min_snr": 10.0, "why": "x" });
    done(&s, "ranges.detect", detect.clone());
    let all = || s.app.state().unwrap().all::<Range>().cloned().collect::<Vec<_>>();
    let at = |ppm: f64| all().into_iter().find(|r| r.from >= ppm && r.to <= ppm);
    let (gone, before) = (at(7.32).unwrap(), all().len());
    s.run(Command::RangesRemove { ranges: vec![gone.id.clone()] }).unwrap();
    let said = done(&s, "ranges.detect", detect.clone());
    assert!(at(7.32).is_none() && all().len() == before - 1, "{said}");
    assert!(said.contains("1 of these left out") && said.contains("integral 7.3"), "{said}");
    // One by one: the same, a part of it, a wider one; and the limits of another one drawn over it.
    let (a, b) = (gone.from, gone.to);
    for (from, to) in [(a, b), (a - (a - b) * 0.3, b), (a + 0.02, b - 0.02)] {
        let input = json!({ "spectrum": proton, "from": from, "to": to, "protons": 1.0, "why": "x" });
        let refused = call(&s, "ranges.add", input);
        assert!(refused.is_error && refused.text.contains("The user decided this"), "{from} {to}: {}", refused.text);
    }
    let other = at(6.64).unwrap();
    let wider = call(&s, "ranges.set", json!({ "range": other.id, "from": a, "why": "x" }));
    assert!(wider.is_error && wider.text.contains("The user decided this"), "{}", wider.text);
    done(&s, "ranges.set", json!({ "range": other.id, "from": other.from + 0.005, "why": "x" }));
    // Its place goes with the spectrum.
    let reference = |from: f64, to: f64| {
        let spectrum = proton.clone();
        s.run(Command::SpectrumReference { spectrum, dimension: 0, from, to, linked: false }).unwrap();
    };
    reference(7.0, 7.4);
    assert!(done(&s, "ranges.detect", detect.clone()).contains("integral 7.7"));
    reference(7.4, 7.0);
    // A person who integrates there again, with limits of their own, no longer objects.
    s.run(Command::RangesAdd { spectrum: proton.clone(), from: a, to: b, protons: Some(1.0) }).unwrap();
    assert!(!done(&s, "ranges.detect", detect).contains("left out") && at(7.32).is_some());
}

/// Atoms without a shift look all alike, so they are counted.
#[test]
fn an_oxygen_a_person_removed_is_not_proposed_again() {
    let s = session();
    s.work_through();
    let oxygens = || {
        let state = s.app.state().unwrap();
        state.all::<Atom>().filter(|a| a.element == "O").map(|a| a.id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(oxygens().len(), 2);
    s.run(Command::AtomsRemove { atoms: vec![oxygens()[1].clone()] }).unwrap();
    let said = done(&s, "atoms.propose", json!({}));
    assert_eq!(oxygens().len(), 1, "{said}");
    assert!(said.contains("1 of these left out, because a person removed them before: O"), "{said}");
    // Another formula asks for other atoms.
    let formula =
        |f: &str| Command::SampleSet { formula: Some(f.into()), charge: None, solvent: None, exact_mass: None };
    s.run(formula("C14H18O3")).unwrap();
    assert!(!done(&s, "atoms.propose", json!({})).contains("left out"));
    assert_eq!(oxygens().len(), 3);
}

/// The whole way: the model searches again, is told what is missing, asks for it, and gets it after a yes.
#[test]
fn a_model_is_told_what_was_left_out_and_asks_for_it() {
    let s = session();
    s.import();
    let ask = |method: &str, params: Value| match handle(&s.app, method, params).unwrap() {
        Answer::Json(value) => value,
        Answer::Data(..) => panic!("{method}"),
    };
    let carbon = s.spectrum(SpectrumKind::Carbon).id;
    s.run(Command::PeaksPick { spectrum: carbon.clone(), min_snr: 8.0, region: None }).unwrap();
    let there = || peak(&s, SpectrumKind::Carbon, &[107.20]);
    s.run(Command::PeaksRemove { peaks: vec![there().unwrap().id] }).unwrap();
    let removal = s.app.with_desk(|desk| Ok(desk.journal().last_step())).unwrap();
    let add = json!({ "spectrum": carbon, "at": [107.20], "snap": true, "reach": null, "why": "It is a strong line." });
    let calls = [("peaks_pick", pick(&s)), ("peaks_add", add)].map(|(n, i)| Reply::Calls(vec![(n, i.to_string())]));
    let service = Service::start(Options::default(), calls);
    let way = json!({ "by": "open_ai", "profile": "ollama", "address": format!("{}/v1", service.address) });
    ask("ai.service.set", json!({ "service": { "name": "Ollama", "way": way, "model": "m" } }));
    let id: Id = serde_json::from_value(ask("ai.start", json!({ "service": "ollama" }))["run"].clone()).unwrap();
    let wait = |until: fn(&AiState) -> bool| {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let run = s.app.state().unwrap().get::<AiRun>(&id).cloned().unwrap();
            if until(&run.state) {
                return run.state;
            }
            assert!(Instant::now() < end, "{run:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let AiState::Asking { wants: Some(wish), .. } = wait(|s| !matches!(s, AiState::Running)) else {
        panic!("it was not asked")
    };
    assert!(service.asked()[1].raw.contains("left out, because a person removed them before: 13C 107.20"));
    let change = &wish.changes[0];
    let said = [&change.what.de, &change.before.de, &change.after.de];
    assert_eq!(said, ["Signal bei 107.20 ppm, 13C", "von Dir gelöscht", "Signal der Substanz"]);
    assert_eq!((wish.step, wish.why.as_deref()), (Some(removal), Some("It is a strong line.")));
    assert!(there().is_none());
    ask("ai.decide", json!({ "agree": true }));
    assert_eq!(wait(|s| !s.is_live()), AiState::Finished);
    assert!(there().is_some());
    // The yes holds: the next search no longer leaves it out.
    assert!(!done(&s, "peaks.pick", pick(&s)).contains("left out") && there().is_some());
}
