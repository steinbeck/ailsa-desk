//! What a chemist sees at a glance and a list of numbers does not say: a carbon nothing leads to, a ring the shifts call for and no
//! candidate has, bonds and rings that are rare. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session, settled};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::model::{Hybrid, Id, Link, LinkKind, LinkStatus};
use serde_json::{Value, json};

fn ready() -> Option<Session> {
    let s = session();
    s.can_solve().then_some(s)
}

fn ask(s: &Session, method: &str, params: Value) -> Value {
    match handle(&s.app, method, params).unwrap_or_else(|e| panic!("{method}: {e}")) {
        Reply::Json(value) => value,
        Reply::Data(..) => panic!("no data expected"),
    }
}

/// English text and the things it is about, of the check of this kind.
fn said(s: &Session, kind: &str) -> Option<(String, Vec<Id>)> {
    settled(s);
    let list = ask(s, "checks", json!({}));
    let check = list.as_array().unwrap().iter().find(|c| c["kind"] == kind)?;
    let refs = check["refs"].as_array().unwrap().iter().map(|r| Id::from(r.as_str().unwrap())).collect();
    let next = check["next"]["en"].as_str().unwrap_or_default();
    Some((format!("{} {next}", check["text"]["en"].as_str().unwrap()), refs))
}

fn formula(s: &Session, formula: &str) {
    s.run(Command::SampleSet { formula: Some(formula.into()), charge: None, solvent: None, exact_mass: None }).unwrap();
}

fn atom(s: &Session, element: &str, shift: Option<f64>, hydrogens: u8, hybrid: Hybrid) -> Id {
    let (element, hybrid) = (element.into(), vec![hybrid]);
    let add =
        Command::AtomsAdd { element, shift, hydrogens: vec![hydrogens], hybrid, proton_shifts: vec![], peak: None };
    s.run(add).unwrap().remove(0)
}

#[test]
fn a_carbon_without_hydrogen_that_no_correlation_reaches_is_named() {
    let Some(s) = ready() else { return };
    s.work_through();
    assert!(said(&s, "unreached").is_none());

    let carbon = s.atom(163.11).id;
    assert_eq!(s.atom(163.11).hydrogens.allowed, [0]);
    let state = s.app.state().unwrap();
    let used: Vec<Id> = state
        .all::<Link>()
        .filter(|l| l.kind == LinkKind::Hmbc && l.status == LinkStatus::Used && l.a.contains(&carbon))
        .map(|l| l.id.clone())
        .collect();
    assert!(!used.is_empty());
    let hold = |status| Command::LinksSet { links: used.clone(), status: Some(status), a: None, b: None, reach: None };
    s.run(hold(LinkStatus::Held)).unwrap();
    let (words, refs) = said(&s, "unreached").expect("nothing leads there now");
    assert!(words.contains("163.1") && words.contains("held back"), "{words}");
    assert!(refs.contains(&carbon) && used.iter().all(|l| refs.contains(l)), "{refs:?}");
    // A bond somebody entered holds it in its place as well.
    let other = s.atom(117.32).id;
    let bond = s.run(Command::BondsAdd { a: carbon.clone(), b: other }).unwrap();
    assert!(said(&s, "unreached").is_none());
    s.run(Command::BondsRemove { bonds: bond }).unwrap();
    s.run(hold(LinkStatus::Used)).unwrap();
    assert!(said(&s, "unreached").is_none());
}

/// Phenol, once as it is and once with an entry that excludes the ring.
#[test]
fn a_ring_the_shifts_call_for_and_no_candidate_has() {
    let Some(s) = ready() else { return };
    formula(&s, "C6H6O");
    atom(&s, "C", Some(155.0), 0, Hybrid::Sp2);
    for shift in [129.8, 129.7, 121.0, 115.5, 115.4] {
        atom(&s, "C", Some(shift), 1, Hybrid::Sp2);
    }
    atom(&s, "O", None, 1, Hybrid::Sp3);
    s.app.live.switch(&s.app, true);
    assert!(said(&s, "aromatic_missing").is_none(), "phenol is among them");
    let ring = ask(&s, "fragments.read", json!({ "text": "c1ccccc1" }));
    let args = json!({ "name": "no benzene", "mode": "forbidden", "atoms": ring["atoms"], "bonds": ring["bonds"] });
    ask(&s, "run", json!({ "command": { "cmd": "fragments.add", "args": args } }));
    let (words, _) = said(&s, "aromatic_missing").expect("six carbons at 115 to 155 ppm and no aromatic ring");
    assert!(words.contains("6 carbons") && words.contains("aromatic"), "{words}");
}

/// Right structures without an aromatic ring, which a reviewer found accused of lacking one. Shifts rounded, as in a textbook.
#[test]
fn a_chain_of_double_bonds_lacks_no_ring() {
    let Some(s) = ready() else { return };
    s.app.live.switch(&s.app, true);
    formula(&s, "C8H10O");
    let chain: [(f64, u8); 8] =
        [(193.5, 1), (130.9, 1), (152.2, 1), (127.9, 1), (142.9, 1), (131.4, 1), (136.3, 1), (18.7, 3)];
    let ids: Vec<Id> = chain
        .iter()
        .map(|(shift, h)| atom(&s, "C", Some(*shift), *h, if *h == 3 { Hybrid::Sp3 } else { Hybrid::Sp2 }))
        .collect();
    let oxygen = atom(&s, "O", None, 0, Hybrid::Sp2);
    for pair in ids.windows(2) {
        s.run(Command::BondsAdd { a: pair[0].clone(), b: pair[1].clone() }).unwrap();
    }
    s.run(Command::BondsAdd { a: ids[0].clone(), b: oxygen }).unwrap();
    assert!(
        said(&s, "aromatic_missing").is_none(),
        "four double bonds use up four equivalents, there is no ring at all"
    );
}

#[test]
fn of_equivalent_carbons_one_that_is_reached_is_enough() {
    let Some(s) = ready() else { return };
    s.work_through();
    let (one, other) = (s.atom(117.32).id, s.atom(163.11).id);
    let state = s.app.state().unwrap();
    let used: Vec<Id> = state
        .all::<Link>()
        .filter(|l| l.kind == LinkKind::Hmbc && l.status == LinkStatus::Used && l.a.contains(&other))
        .map(|l| l.id.clone())
        .collect();
    let held = Command::LinksSet { links: used, status: Some(LinkStatus::Held), a: None, b: None, reach: None };
    s.run(held).unwrap();
    assert!(said(&s, "unreached").unwrap().1.contains(&other));
    s.app
        .change(|desk| {
            desk.record(&desk_core::model::Actor::Human, Command::AtomsRenumber {}, None, |tx| {
                for id in [&one, &other] {
                    let mut atom = tx.get::<desk_core::model::Atom>(id).cloned().unwrap();
                    atom.equivalent = Some("pair".into());
                    tx.put(atom);
                }
                Ok(desk_core::exec::Done::new(desk_core::text::Text::new("made equal", "gleichgesetzt")))
            })
        })
        .unwrap();
    assert!(said(&s, "unreached").is_none());
}

#[test]
fn peroxides_and_small_rings_are_pointed_out() {
    let Some(s) = ready() else { return };
    s.app.live.switch(&s.app, true);
    formula(&s, "C2H6O2");
    for (element, shift, hydrogens) in [("C", Some(62.0), 3), ("C", Some(62.1), 3), ("O", None, 0), ("O", None, 0)] {
        atom(&s, element, shift, hydrogens, Hybrid::Sp3);
    }
    let (words, refs) = said(&s, "rare_group").expect("dimethyl peroxide is all there is");
    assert!(words.contains("O–O") && refs.len() == 2, "{words} {refs:?}");

    let Some(s) = ready() else { return };
    s.app.live.switch(&s.app, true);
    formula(&s, "C3H6O");
    for (element, shift, hydrogens) in
        [("C", Some(18.0), 3), ("C", Some(48.0), 2), ("C", Some(48.5), 1), ("O", None, 0)]
    {
        atom(&s, element, shift, hydrogens, Hybrid::Sp3);
    }
    let (words, refs) = said(&s, "rare_group").expect("methyloxirane is all there is");
    assert!(words.contains("ring of three atoms") && refs.len() == 3, "{words} {refs:?}");

    // Ethanol has nothing of the kind.
    let Some(s) = ready() else { return };
    s.app.live.switch(&s.app, true);
    formula(&s, "C2H6O");
    for (element, shift, hydrogens) in [("C", Some(18.0), 3), ("C", Some(58.0), 2), ("O", None, 1)] {
        atom(&s, element, shift, hydrogens, Hybrid::Sp3);
    }
    assert!(said(&s, "rare_group").is_none());
}
