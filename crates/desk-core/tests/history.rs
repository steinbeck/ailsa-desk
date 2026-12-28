//! Properties of the common history: whatever is done can be undone, redone, stored and read back.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::model::{
    Actor, Atom, AtomSet, Consent, Count, DataKind, Entity, Hybrid, Id, Link, LinkKind, LinkStatus, Stored,
};
use desk_core::state::State;
use desk_core::store::{Store, StoreError};
use proptest::prelude::*;

fn desk() -> Desk {
    let mut desk = Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-01-01T00:00:00Z".into())).unwrap();
    desk.guard().saw("ai1", 0);
    desk
}

fn ai() -> Actor {
    Actor::Ai { run: "ai1".into(), model: "test".into() }
}

fn add_atom(element: &str, hydrogens: Vec<u8>) -> Command {
    Command::AtomsAdd {
        element: element.into(),
        shift: Some(30.0),
        hydrogens,
        hybrid: vec![Hybrid::Sp3, Hybrid::Sp2],
        proton_shifts: vec![],
        peak: None,
    }
}

fn hmbc(a: Id, b: Id, status: LinkStatus) -> Command {
    Command::LinksAdd { kind: LinkKind::Hmbc, a: vec![a], b: vec![b], status, reach: None }
}

/// What a user might do next; numbers pick among the entities present.
#[derive(Debug, Clone)]
enum Act {
    Add(u8, bool),
    Set(usize, u8),
    Equivalent(usize, u8),
    Remove(usize),
    Link(usize, usize, bool),
    Hold(usize),
    Bond(usize, usize),
    Rule(usize, u8),
    Note(usize),
    Undo,
    Redo,
    Withdraw(u64),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        5 => (0u8..4, any::<bool>()).prop_map(|(h, c)| Act::Add(h, c)),
        2 => (any::<usize>(), 0u8..4).prop_map(|(i, h)| Act::Set(i, h)),
        1 => (any::<usize>(), 1u8..4).prop_map(|(i, n)| Act::Equivalent(i, n)),
        1 => any::<usize>().prop_map(Act::Remove),
        4 => (any::<usize>(), any::<usize>(), any::<bool>()).prop_map(|(a, b, u)| Act::Link(a, b, u)),
        2 => any::<usize>().prop_map(Act::Hold),
        1 => (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Act::Bond(a, b)),
        1 => (any::<usize>(), 0u8..3).prop_map(|(a, n)| Act::Rule(a, n)),
        1 => any::<usize>().prop_map(Act::Note),
        3 => Just(Act::Undo),
        2 => Just(Act::Redo),
        1 => (1u64..40).prop_map(Act::Withdraw),
    ]
}

fn pick<T: Stored>(state: &State, n: usize) -> Option<Id> {
    let ids: Vec<Id> = state
        .all::<T>()
        .map(|e| {
            let entity: Entity = e.clone().into();
            entity.id().clone()
        })
        .collect();
    (!ids.is_empty()).then(|| ids[n % ids.len()].clone())
}

fn command_for(act: &Act, state: &State) -> Option<Command> {
    let atom = |n: &usize| pick::<Atom>(state, *n);
    Some(match act {
        Act::Add(h, true) => add_atom("C", vec![*h]),
        Act::Add(h, false) => add_atom("O", vec![(*h).min(2)]),
        Act::Set(i, h) => Command::AtomsSet {
            atom: atom(i)?,
            shift: None,
            hydrogens: Some(vec![*h, 1]),
            hybrid: None,
            charge: None,
            valence: None,
            proton_shifts: None,
        },
        Act::Equivalent(i, n) => Command::AtomsSetEquivalents { atom: atom(i)?, count: *n },
        Act::Remove(i) => Command::AtomsRemove { atoms: vec![atom(i)?] },
        Act::Link(a, b, used) => hmbc(atom(a)?, atom(b)?, if *used { LinkStatus::Used } else { LinkStatus::Held }),
        Act::Hold(i) => Command::LinksSet {
            links: vec![pick::<Link>(state, *i)?],
            status: Some(LinkStatus::Held),
            a: None,
            b: None,
            reach: None,
        },
        Act::Bond(a, b) => Command::BondsAdd { a: atom(a)?, b: atom(b)? },
        Act::Rule(a, n) => Command::RulesAdd {
            atoms: vec![atom(a)?],
            count: Count::AtLeast,
            n: *n,
            of: AtomSet::Element { symbol: "C".into() },
        },
        Act::Note(i) => Command::NotesAdd { about: Some(atom(i)?), text: "look".into() },
        Act::Undo | Act::Redo | Act::Withdraw(_) => return None,
    })
}

/// Carries out an act if it is possible; refusals are part of the game but must change nothing.
fn play(desk: &mut Desk, act: &Act) {
    let before = desk.state().clone();
    let steps = desk.journal().last_step();
    let who = if steps.is_multiple_of(2) { Actor::Human } else { ai() };
    let refused = match act {
        Act::Undo => desk.undo(&who).is_err(),
        Act::Redo => desk.redo(&who).is_err(),
        Act::Withdraw(n) => desk.withdraw(&who, *n).is_err(),
        other => match command_for(other, desk.state()) {
            Some(command) => desk.run(&who, command, Some("test".into())).is_err(),
            None => return,
        },
    };
    if refused {
        assert_eq!(desk.state(), &before, "a refused command changed something");
        assert_eq!(desk.journal().last_step(), steps);
    }
}

/// No link, bond, rule, note or fragment points to something that is gone.
fn no_dangling(state: &State) {
    for entity in state.entities() {
        for id in desk_core::refs::references(entity) {
            assert!(state.get_entity(id).is_some(), "{} points to {id}, which is gone", entity.id());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    #[test]
    fn history_holds(acts in prop::collection::vec(act(), 1..60)) {
        let mut desk = desk();
        let mut seen = vec![desk.state().clone()];
        for a in &acts {
            play(&mut desk, a);
            no_dangling(desk.state());
            if desk.journal().last_step() == seen.len() as u64 {
                seen.push(desk.state().clone());
            }
        }
        let end = desk.state().clone();

        // Looking back shows each step as it was, the last one as it is.
        prop_assert_eq!(seen.len() as u64, desk.journal().last_step() + 1);
        for (step, state) in seen.iter().enumerate() {
            prop_assert_eq!(&desk.journal().state_after(step as u64).unwrap(), state);
        }
        prop_assert!(desk.journal().state_after(seen.len() as u64).is_err());

        // The file alone gives the same state.
        let loaded = desk.store().load().unwrap();
        prop_assert!(loaded.damage.is_none());
        let (_, again, mismatch) = desk_core::journal::Journal::replay(loaded.entries);
        prop_assert!(mismatch.is_none());
        prop_assert_eq!(&again, &end);

        // Undoing everything empties the project, redoing everything restores it.
        let mut undone = 0;
        while desk.undo(&Actor::Human).is_ok() {
            undone += 1;
        }
        prop_assert!(desk.state().is_empty(), "left over: {:?}", desk.state().entities().collect::<Vec<_>>());
        for _ in 0..undone {
            desk.redo(&Actor::Human).unwrap();
        }
        prop_assert_eq!(desk.state().entities().collect::<Vec<_>>(), end.entities().collect::<Vec<_>>());
    }
}

#[test]
fn the_steps_about_an_atom_include_its_correlations() {
    let mut desk = desk();
    let mut add = || desk.run(&Actor::Human, add_atom("C", vec![1]), None).unwrap().created.remove(0);
    let (a, b, c) = (add(), add(), add());
    let link = desk.run(&Actor::Human, hmbc(a.clone(), b.clone(), LinkStatus::Used), None).unwrap().created.remove(0);
    desk.run(&Actor::Human, Command::LinksRemove { links: vec![link.clone()] }, None).unwrap();
    desk.run(&Actor::Human, Command::AtomsRemove { atoms: vec![b.clone()] }, None).unwrap();
    let about = |ids: &[&Id]| desk.journal().about(&ids.iter().map(|id| (*id).clone()).collect::<Vec<_>>());
    assert_eq!(about(&[&a]), [1, 4, 5]);
    // Also of what no longer exists.
    assert_eq!(about(&[&b]), [2, 4, 5, 6]);
    assert_eq!(about(&[&link]), [4, 5]);
    assert_eq!(about(&[&a, &c]), [1, 3, 4, 5]);
    assert!(about(&[]).is_empty());
    assert_eq!(desk.journal().last_known(&b).map(|e| e.id().clone()), Some(b));
}

#[test]
fn ids_are_not_used_twice() {
    let mut desk = desk();
    let first = desk.run(&Actor::Human, add_atom("C", vec![0]), None).unwrap().created.remove(0);
    desk.undo(&Actor::Human).unwrap();
    let second = desk.run(&Actor::Human, add_atom("C", vec![0]), None).unwrap().created.remove(0);
    assert_ne!(first, second);
}

#[test]
fn an_ai_has_to_give_a_reason_and_cannot_do_everything() {
    let mut desk = desk();
    let formula = Command::SampleSet { formula: Some("C6H6".into()), charge: None, solvent: None, exact_mass: None };
    assert_eq!(desk.run(&ai(), formula.clone(), None).unwrap_err().code, "invalid");
    desk.run(&ai(), formula, Some("given by HRMS".into())).unwrap();
    let consent =
        Command::ConsentGive { recipient: "x".into(), address: "x.org".into(), kinds: DataKind::ALL.to_vec() };
    assert_eq!(desk.run(&ai(), consent, Some("please".into())).unwrap_err().code, "not_allowed");
    let import = Command::DataImport { paths: vec!["/etc".into()] };
    assert_eq!(desk.run(&ai(), import, Some("look".into())).unwrap_err().code, "not_allowed");
}

#[test]
fn a_step_others_built_on_cannot_be_withdrawn_alone() {
    let mut desk = desk();
    desk.run(&Actor::Human, add_atom("C", vec![1]), None).unwrap();
    desk.run(&Actor::Human, add_atom("C", vec![0]), None).unwrap();
    desk.run(&Actor::Human, hmbc("a2".into(), "a1".into(), LinkStatus::Used), None).unwrap();
    let refusal = desk.withdraw(&Actor::Human, 1).unwrap_err();
    assert!(refusal.text.en.contains("step 3"), "{refusal}");
    desk.withdraw(&Actor::Human, 3).unwrap();
    desk.withdraw(&Actor::Human, 1).unwrap();
    assert_eq!(desk.state().all::<Atom>().count(), 1);
}

#[test]
fn a_damaged_file_opens_up_to_the_damage_for_reading() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Prüfung 1.ailsadesk");
    let clock = || -> desk_core::desk::Clock { Box::new(|| "2026-01-01T00:00:00Z".into()) };
    {
        let mut desk = Desk::new(Store::create(&path).unwrap(), clock()).unwrap();
        for n in 1..=5 {
            let note = Command::NotesAdd { about: None, text: format!("note {n}") };
            desk.run(&Actor::Human, note, None).unwrap();
        }
    }
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("UPDATE journal SET entry = substr(entry, 1, 40) WHERE step = 4", []).unwrap();
    drop(db);
    let mut desk = Desk::new(Store::open(&path).unwrap(), clock()).unwrap();
    assert!(desk.damage().is_some());
    assert_eq!(desk.state().len(), 3);
    let note = Command::NotesAdd { about: None, text: "more".into() };
    assert!(desk.run(&Actor::Human, note, None).is_err());
}

#[test]
fn other_files_are_recognised_as_such() {
    let folder = tempfile::tempdir().unwrap();
    let text = folder.path().join("a.ailsadesk");
    std::fs::write(&text, "not a database, but long enough to be taken for one. ".repeat(20)).unwrap();
    assert!(matches!(Store::open(&text), Err(StoreError::NotAProject)));
    let newer = folder.path().join("b.ailsadesk");
    drop(Store::create(&newer).unwrap());
    rusqlite::Connection::open(&newer).unwrap().execute_batch("PRAGMA user_version = 99").unwrap();
    assert!(matches!(Store::open(&newer), Err(StoreError::TooNew { found: 99 })));
}

#[test]
fn a_transcript_is_kept_line_by_line() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::create(&folder.path().join("a.ailsadesk")).unwrap();
    assert_eq!(store.add_line("ai1", "{}").unwrap(), 1);
    assert_eq!(store.add_line("ai2", "{\"a\":1}").unwrap(), 1);
    assert_eq!(store.add_line("ai1", "{\"b\":\"'\"}").unwrap(), 2);
    assert_eq!(store.lines("ai1", 1).unwrap(), [(2, "{\"b\":\"'\"}".to_owned())]);
    let copy = folder.path().join("b.ailsadesk");
    store.copy_to(&copy).unwrap();
    assert_eq!(Store::open(&copy).unwrap().lines("ai1", 0).unwrap().len(), 2);
}

#[test]
fn an_agreement_names_whom_where_and_what_and_can_be_taken_back() {
    let mut desk = desk();
    let give = |kinds: &[DataKind], address: &str| Command::ConsentGive {
        recipient: "Anthropic".into(),
        address: address.into(),
        kinds: kinds.to_vec(),
    };
    assert_eq!(desk.run(&Actor::Human, give(&[], "x.org"), None).unwrap_err().code, "invalid");
    let first = desk.run(&Actor::Human, give(&[DataKind::Peaks], "x.org"), None).unwrap();
    assert_eq!(first.text.en, "Agreed that Anthropic (x.org) receives: peak lists and integrals");
    let id = first.created[0].clone();
    // Wider, for the same address: the same agreement. Another address: another one.
    let wider = desk.run(&Actor::Human, give(&[DataKind::Notes, DataKind::Peaks], "x.org"), None).unwrap();
    assert_eq!(wider.created.first(), Some(&id));
    desk.run(&Actor::Human, give(&[DataKind::Peaks], "y.org"), None).unwrap();
    assert_eq!(desk.state().all::<Consent>().count(), 2);
    assert_eq!(desk.state().get::<Consent>(&id).unwrap().kinds, [DataKind::Peaks, DataKind::Notes]);
    desk.run(&Actor::Human, Command::ConsentWithdraw { consent: id.clone() }, None).unwrap();
    assert!(desk.state().get::<Consent>(&id).is_none());
    assert!(desk.undo(&Actor::Human).is_err(), "what was agreed to is a fact");
}
