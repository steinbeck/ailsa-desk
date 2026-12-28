//! Sulfones, nitro compounds, salts: entered by hand as with the buttons of the window, from the atoms to the first candidate.
//! Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_app::candidates::{Candidate, CandidateList};
use desk_app::checks::{Check, CheckKind, Weight};
use desk_app::conditions::Named;
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, EngineRun, Id, RunState, SearchOutcome};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn ready() -> Option<Session> {
    let s = session();
    if s.can_solve() {
        return Some(s);
    }
    eprintln!("skipped: LSD or the chemistry service is missing");
    None
}

fn run(s: &Session, name: &str, args: Value) -> Result<Vec<Id>, Refusal> {
    let command: Command = serde_json::from_value(json!({ "cmd": name, "args": args })).unwrap();
    s.app.run(&Actor::Human, command, None).map(|r| r.created)
}

fn ask<T: DeserializeOwned>(s: &Session, method: &str, params: Value) -> T {
    match handle(&s.app, method, params).unwrap() {
        Reply::Json(value) => serde_json::from_value(value).unwrap(),
        Reply::Data(..) => panic!("no data expected"),
    }
}

/// Carbons with shift, hydrogens and hybridisation; heteroatoms as the button for a new atom enters them.
fn enter(s: &Session, formula: &str, carbons: &[(f64, u8, &str)], others: &[&str]) -> Vec<Id> {
    run(s, "sample.set", json!({ "formula": formula })).unwrap();
    let add = |element: &str, shift: Option<f64>, hydrogens: &[u8], hybrid: &[&str]| {
        let args = json!({ "element": element, "shift": shift, "hydrogens": hydrogens, "hybrid": hybrid, "proton_shifts": [] });
        run(s, "atoms.add", args).unwrap().remove(0)
    };
    let mut ids: Vec<Id> = carbons.iter().map(|(shift, h, y)| add("C", Some(*shift), &[*h], &[y])).collect();
    ids.extend(others.iter().map(|e| add(e, None, if *e == "N" { &[0, 1, 2] } else { &[0, 1] }, &["sp2", "sp3"])));
    ids
}

fn search(s: &Session) -> (SearchOutcome, Vec<String>, Vec<Check>) {
    let id = run(s, "search.start", json!({ "long_range": null })).unwrap().remove(0);
    let end = Instant::now() + Duration::from_secs(60);
    let done = loop {
        let run = s.app.state().unwrap().get::<EngineRun>(&id).cloned().unwrap();
        if run.state == RunState::Done {
            break run;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    };
    let list: CandidateList = ask(s, "candidates", json!({ "run": id, "most": 200 }));
    let checks = ask(s, "checks", json!({ "run": id }));
    (done.outcome, list.items.into_iter().map(|c| c.smiles).collect(), checks)
}

/// What the window draws in front after the last search.
fn first(s: &Session) -> Candidate {
    let run = s.app.state().unwrap().all::<EngineRun>().max_by_key(|r| r.of_step).unwrap().id.clone();
    ask::<CandidateList>(s, "candidates", json!({ "run": run, "most": 1 })).items.remove(0)
}

fn assumed(checks: &[Check]) -> Option<&Check> {
    checks.iter().find(|c| c.kind == CheckKind::BondsAssumed)
}

/// Rounded shifts of nitrobenzene; equal carbons a tenth apart, as if nobody had noticed that they are equal.
const NITROBENZENE: [(f64, u8, &str); 6] =
    [(148.2, 0, "sp2"), (134.6, 1, "sp2"), (129.4, 1, "sp2"), (129.3, 1, "sp2"), (123.6, 1, "sp2"), (123.5, 1, "sp2")];
/// Carbon and proton of its correlations over two and three bonds.
#[rustfmt::skip]
const PAIRS: [(usize, usize); 17] = [
    (0, 2), (0, 3), (0, 4), (0, 5), (1, 4), (1, 5), (2, 3), (2, 4), (3, 5),
    (4, 1), (4, 5), (5, 1), (5, 4), (4, 2), (5, 3), (2, 1), (3, 1),
];

#[test]
fn a_nitro_compound_is_not_missed_in_silence() {
    let Some(s) = ready() else { return };
    let ids = enter(&s, "C6H5NO2", &NITROBENZENE, &["N", "O", "O"]);
    for (c, h) in PAIRS {
        run(&s, "links.add", json!({ "kind": "hmbc", "a": [ids[c]], "b": [ids[h]], "status": "used", "reach": null }))
            .unwrap();
    }
    // Before: two structures, a dioxaziridine in front, and no objection.
    let (outcome, found, checks) = search(&s);
    assert_eq!(outcome, SearchOutcome::Solutions);
    assert!(!found.contains(&"O=[N+]([O-])c1ccccc1".to_owned()));
    let said = assumed(&checks).expect("the assumption is named");
    assert_eq!((said.weight, &said.refs), (Weight::Caution, &vec![ids[6].clone()]));
    assert!(said.text.en.starts_with("N1 was taken with 3 bonds: no nitro group"), "{}", said.text.en);
    assert!(said.text.de.starts_with("N1 wurde mit 3 Bindungen angenommen: keine Nitrogruppe"), "{}", said.text.de);
    let names: Vec<Named> = ask(&s, "conditions.list", json!({}));
    let bonds = names.iter().find(|n| n.id == "valence:N").expect("listed among what is assumed");
    assert!(bonds.text.de.contains("N1 hat 3 Bindungen") && bonds.text.de.contains("kein N-Oxid"), "{:?}", bonds.text);

    // Left open, both are searched, and the right one comes first.
    run(&s, "atoms.set", json!({ "atom": ids[6], "valence": [3, 5] })).unwrap();
    let (outcome, found, checks) = search(&s);
    assert_eq!((outcome, found[0].as_str()), (SearchOutcome::Solutions, "O=[N+]([O-])c1ccccc1"));
    assert!(found.len() > 1 && assumed(&checks).is_none());

    // Its picture has the charges that belong to its bonds: no oxygen with one bond and nothing at it.
    let first = first(&s);
    for (i, atom) in first.atoms.iter().enumerate().filter(|(_, a)| a.element != "C") {
        let made: u8 = first.bonds.iter().filter(|b| b.a as usize == i || b.b as usize == i).map(|b| b.order).sum();
        let usual = if atom.element == "N" { 3 } else { 2 };
        assert_eq!(i32::from(made), usual + i32::from(atom.charge), "{atom:?}");
    }

    // Said on purpose, the usual number is a decision and no assumption any more.
    run(&s, "atoms.set", json!({ "atom": ids[6], "valence": [3] })).unwrap();
    let (_, found, checks) = search(&s);
    assert!(!found.contains(&"O=[N+]([O-])c1ccccc1".to_owned()) && assumed(&checks).is_none());
}

#[test]
fn the_formula_decides_whether_there_is_anything_to_ask() {
    let Some(s) = ready() else { return };
    enter(&s, "C2H6O2S", &[(42.6, 3, "sp3"), (42.7, 3, "sp3")], &["S", "O", "O"]);
    let (_, found, checks) = search(&s);
    assert!(!found.contains(&"CS(C)(=O)=O".to_owned()));
    assert!(assumed(&checks).unwrap().text.en.contains("no sulfone"));
    let s = ready().unwrap();
    enter(&s, "C2H6S", &[(19.3, 3, "sp3"), (19.4, 3, "sp3")], &["S"]);
    let (_, found, checks) = search(&s);
    assert_eq!((found, assumed(&checks)), (vec!["CSC".to_owned()], None));
}

/// Choline: the cation alone, without its counter-ion.
#[test]
fn an_ion_is_found_once_an_atom_has_its_charge() {
    let Some(s) = ready() else { return };
    let ch3 = [(54.1, 3, "sp3"), (54.2, 3, "sp3"), (54.3, 3, "sp3"), (55.8, 2, "sp3"), (67.6, 2, "sp3")];
    let ids = enter(&s, "C5H14NO+", &ch3, &["N", "O"]);
    // An odd sum of valences would only say "nothing fits".
    let refused = run(&s, "search.start", json!({ "long_range": null })).unwrap_err();
    assert!(refused.text.en.contains("charge of 0 together, the substance +1"), "{refused}");
    run(&s, "atoms.set", json!({ "atom": ids[5], "charge": 1, "hydrogens": [0, 1, 2, 3] })).unwrap();
    let (outcome, found, checks) = search(&s);
    assert_eq!(outcome, SearchOutcome::Solutions);
    assert_eq!(found[0], "C[N+](C)(C)CCO");
    // A charged nitrogen has four bonds; there is no question about five.
    assert!(assumed(&checks).is_none());
}
