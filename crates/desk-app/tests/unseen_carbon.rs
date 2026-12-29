//! Strong cross-peaks of a carbon nobody saw. They are the only trace it leaves, so they have to come up without anybody
//! asking. What they should be is read from the same spectrum with the carbon in the list. Needs LSD.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session, settled};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::model::{Actor, Atom, Id, Link, LinkKind, LinkStatus, Peak, PeakRole, SpectrumKind};
use desk_core::text::Text;
use serde_json::{Value, json};

const UNSEEN: f64 = 117.32;

/// There are doubts only about a result, so the search that runs along has to be through.
fn unexplained(s: &Session) -> Option<Value> {
    settled(s);
    let Reply::Json(list) = handle(&s.app, "checks", json!({})).unwrap() else { panic!("no data expected") };
    list.as_array().unwrap().iter().find(|c| c["kind"] == "cross_peaks_unexplained").cloned()
}

/// Cross-peaks of the HMBC without a correlation.
fn loose(s: &Session) -> Vec<Peak> {
    let spectrum = s.spectrum(SpectrumKind::Hmbc).id;
    let state = s.app.state().unwrap();
    let linked: Vec<Id> = state.all::<Link>().filter_map(|l| l.peak.clone()).collect();
    state.all::<Peak>().filter(|p| p.spectrum == spectrum && !linked.contains(&p.id)).cloned().collect()
}

/// `… 4 at 117.4 ppm (protons …`: how many cross-peaks at which carbon shift, if it is the one row named.
fn row(text: &str) -> (usize, f64) {
    let words: Vec<&str> = text.split(' ').collect();
    let at = words.windows(4).filter(|w| w[1] == "at" && w[3] == "ppm").collect::<Vec<_>>();
    let [one] = at.as_slice() else { panic!("not one row: {text}") };
    (one[0].parse().unwrap(), one[2].parse().unwrap())
}

fn ready() -> Option<Session> {
    let s = session();
    if s.can_solve() {
        return Some(s);
    }
    eprintln!("skipped: LSD or the chemistry is missing");
    None
}

/// Proposes the correlations again and returns what the record says about it.
fn propose(s: &Session) -> Text {
    let spectrum = s.spectrum(SpectrumKind::Hmbc).id;
    let command = Command::LinksPropose { spectrum, tolerance_indirect: 0.0, tolerance_proton: 0.0 };
    s.app.run(&Actor::Human, command, None).unwrap().text
}

fn role(s: &Session, peaks: Vec<Id>, role: PeakRole) {
    s.run(Command::PeaksSetRole { peaks, role }).unwrap();
}

/// Where the carbon has its correlations when it is known: proton shifts of those that count, strongest noise ratio aside.
fn expected(s: &Session) -> Vec<f64> {
    s.work_through();
    assert!(unexplained(s).is_none(), "nothing is missing in the example: {:?}", unexplained(s));
    let carbon = s.atom(UNSEEN).id;
    let state = s.app.state().unwrap();
    let mut at: Vec<f64> = state
        .all::<Link>()
        .filter(|l| l.kind == LinkKind::Hmbc && l.a == [carbon.clone()] && l.status == LinkStatus::Used)
        .map(|l| state.get::<Peak>(l.peak.as_ref().unwrap()).unwrap().at[1])
        .collect();
    at.sort_by(f64::total_cmp);
    assert_eq!(at.len(), 4, "{at:?}");
    at
}

#[test]
fn a_carbon_nobody_saw_shows_in_its_cross_peaks() {
    let (Some(whole), Some(s)) = (ready(), ready()) else { return };
    let wanted = expected(&whole);
    s.work_through_without(&[UNSEEN]);
    let mut found = loose(&s);
    found.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]));
    assert_eq!(found.len(), wanted.len(), "{found:?}");
    for (peak, proton) in found.iter().zip(&wanted) {
        assert!((peak.at[0] - UNSEEN).abs() < 0.3 && (peak.at[1] - proton).abs() < 0.015, "{proton}: {:?}", peak.at);
    }
    let said = unexplained(&s).expect("four strong cross-peaks belong to no carbon");
    let text = said["text"]["en"].as_str().unwrap();
    assert!(row(text).0 == 4 && (row(text).1 - UNSEEN).abs() < 0.3, "{text}");
    assert_eq!(said["refs"].as_array().unwrap().len(), 4);
    // The line somebody took for an impurity is right there.
    assert!(said["next"]["en"].as_str().unwrap().contains("117.32"), "{}", said["next"]);

    // Again: the same four, not eight. One a person judged stays judged.
    let told = propose(&s);
    assert!(told.en.ends_with("; 4 strong cross-peaks fit no carbon of the list"), "{}", told.en);
    assert!(told.de.ends_with("; 4 starke Kreuzsignale passen zu keinem Kohlenstoff der Liste"), "{}", told.de);
    assert_eq!(loose(&s).len(), 4);
    role(&s, vec![loose(&s)[0].id.clone()], PeakRole::Artefact);
    propose(&s);
    assert_eq!(loose(&s).len(), 4);
    assert_eq!(row(unexplained(&s).unwrap()["text"]["en"].as_str().unwrap()).0, 3);
}

#[test]
fn once_the_carbon_is_there_nothing_is_left_over() {
    let Some(s) = ready() else { return };
    s.work_through_without(&[UNSEEN]);
    let without =
        s.app.state().unwrap().all::<Atom>().find(|a| a.element == "C" && a.shift.is_none()).unwrap().id.clone();
    s.run(Command::AtomsSet {
        atom: without,
        shift: Some(UNSEEN),
        hydrogens: None,
        hybrid: None,
        charge: None,
        valence: None,
        proton_shifts: None,
    })
    .unwrap();
    // The atom is there, its correlations are not: that is another matter than a missing carbon.
    let said = unexplained(&s).unwrap();
    let text = said["text"]["en"].as_str().unwrap();
    assert!(!text.contains("belong to no atom") && row(text).0 == 4, "{text}");
    propose(&s);
    assert!(loose(&s).is_empty(), "{:?}", loose(&s));
    assert!(unexplained(&s).is_none());
}

/// What spoke for a carbon goes when its proton goes.
#[test]
fn what_lost_its_reason_does_not_stay() {
    let Some(s) = ready() else { return };
    s.work_through_without(&[UNSEEN]);
    let at_proton = |s: &Session| loose(s).iter().filter(|p| (p.at[1] - 6.64).abs() < 0.015).count();
    assert_eq!(at_proton(&s), 1);
    s.run(Command::AtomsRemove { atoms: vec![s.atom(107.20).id] }).unwrap();
    propose(&s);
    assert_eq!(at_proton(&s), 0, "{:?}", loose(&s));
}
