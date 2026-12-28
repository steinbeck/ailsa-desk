//! An AI neither acts on an outdated picture nor changes what a person decided.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::{Desk, Receipt};
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Hybrid, Id, Link, LinkKind, LinkStatus};
use desk_core::store::Store;

fn desk() -> Desk {
    Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-01-01T00:00:00Z".into())).unwrap()
}

fn ai() -> Actor {
    Actor::Ai { run: "ai1".into(), model: "test".into() }
}

fn informed(desk: &mut Desk) {
    let step = desk.journal().last_step();
    desk.guard().saw("ai1", step);
}

/// The AI acts after hearing all news.
fn by_ai(desk: &mut Desk, command: Command) -> Result<Receipt, Refusal> {
    informed(desk);
    desk.run(&ai(), command, Some("because".into()))
}

fn by_hand(desk: &mut Desk, command: Command) -> Receipt {
    desk.run(&Actor::Human, command, None).unwrap()
}

fn atom(shift: f64, hydrogens: Vec<u8>) -> Command {
    Command::AtomsAdd {
        element: "C".into(),
        shift: Some(shift),
        hydrogens,
        hybrid: vec![Hybrid::Sp3, Hybrid::Sp2],
        proton_shifts: vec![],
        peak: None,
    }
}

fn set(atom: &Id, hydrogens: Option<Vec<u8>>, hybrid: Option<Vec<Hybrid>>) -> Command {
    Command::AtomsSet {
        atom: atom.clone(),
        shift: None,
        hydrogens,
        hybrid,
        charge: None,
        valence: None,
        proton_shifts: None,
    }
}

fn hmbc(a: &Id, b: &Id) -> Command {
    Command::LinksAdd {
        kind: LinkKind::Hmbc,
        a: vec![a.clone()],
        b: vec![b.clone()],
        status: LinkStatus::Used,
        reach: None,
    }
}

fn status(link: &Id, status: LinkStatus) -> Command {
    Command::LinksSet { links: vec![link.clone()], status: Some(status), a: None, b: None, reach: None }
}

/// Two atoms made by the AI and a link between them made by the AI.
fn case() -> (Desk, Id, Id, Id) {
    let mut desk = desk();
    let a = by_ai(&mut desk, atom(30.0, vec![0, 1, 2])).unwrap().created[0].clone();
    let b = by_ai(&mut desk, atom(20.0, vec![3])).unwrap().created[0].clone();
    let l = by_ai(&mut desk, hmbc(&a, &b)).unwrap().created[0].clone();
    (desk, a, b, l)
}

fn code(result: Result<Receipt, Refusal>) -> String {
    result.unwrap_err().code
}

#[test]
fn an_ai_that_has_not_heard_the_news_is_stopped() {
    let (mut desk, a, _, _) = case();
    by_hand(&mut desk, set(&a, Some(vec![1]), None));
    let before = desk.state().clone();
    let refused = desk.run(&ai(), atom(40.0, vec![2]), Some("because".into())).unwrap_err();
    assert_eq!(refused.code, "outdated");
    assert_eq!(*desk.state(), before);
    assert_eq!(desk.news(&ai()).len(), 1);
    assert!(by_ai(&mut desk, atom(40.0, vec![2])).is_ok());
}

#[test]
fn what_a_person_decided_stays_field_by_field() {
    let (mut desk, a, _, l) = case();
    by_hand(&mut desk, set(&a, Some(vec![1]), None));
    assert_eq!(code(by_ai(&mut desk, set(&a, Some(vec![2]), None))), "human_decision");
    assert_eq!(code(by_ai(&mut desk, Command::AtomsRemove { atoms: vec![a.clone()] })), "human_decision");
    // The person said nothing about the hybridisation.
    assert!(by_ai(&mut desk, set(&a, None, Some(vec![Hybrid::Sp2]))).is_ok());
    by_hand(&mut desk, status(&l, LinkStatus::Rejected));
    assert_eq!(code(by_ai(&mut desk, status(&l, LinkStatus::Used))), "human_decision");
    assert_eq!(desk.state().get::<Link>(&l).unwrap().status, LinkStatus::Rejected);
}

#[test]
fn an_objection_to_a_step_of_the_ai_counts_as_a_decision() {
    let (mut desk, a, b, l) = case();
    by_ai(&mut desk, set(&a, Some(vec![2]), None)).unwrap();
    desk.undo(&Actor::Human).unwrap();
    assert_eq!(code(by_ai(&mut desk, set(&a, Some(vec![2]), None))), "human_decision");
    // Removing and entering the same again is no way around it.
    by_hand(&mut desk, Command::LinksRemove { links: vec![l] });
    assert_eq!(code(by_ai(&mut desk, hmbc(&a, &b))), "human_decision");
}

#[test]
fn a_step_the_person_took_back_no_longer_counts() {
    let (mut desk, a, _, l) = case();
    by_hand(&mut desk, set(&a, Some(vec![1]), None));
    desk.undo(&Actor::Human).unwrap();
    assert!(by_ai(&mut desk, set(&a, Some(vec![2]), None)).is_ok());
    let step = by_hand(&mut desk, status(&l, LinkStatus::Held)).step.unwrap();
    by_hand(&mut desk, Command::NotesAdd { about: None, text: "later".into() });
    desk.withdraw(&Actor::Human, step).unwrap();
    assert!(by_ai(&mut desk, status(&l, LinkStatus::Held)).is_ok());
}

#[test]
fn with_agreement_it_is_changed_once_and_recorded_as_such() {
    let (mut desk, a, _, _) = case();
    by_hand(&mut desk, set(&a, Some(vec![1]), None));
    informed(&mut desk);
    let wish = set(&a, Some(vec![2]), None);
    // Agreement to something else does not help.
    desk.guard().agree(Some((ai(), set(&a, Some(vec![0]), None))));
    assert_eq!(code(by_ai(&mut desk, wish.clone())), "human_decision");
    desk.guard().agree(Some((ai(), wish.clone())));
    let step = by_ai(&mut desk, wish).unwrap().step.unwrap();
    assert!(desk.journal().entry(step).unwrap().agreed);
    assert_eq!(desk.state().get::<Atom>(&a).unwrap().hydrogens.allowed, vec![2]);
    // The question now belongs to the AI again.
    assert!(by_ai(&mut desk, set(&a, Some(vec![0]), None)).is_ok());
}

#[test]
fn settings_and_formula_of_a_person_stay() {
    let mut desk = desk();
    let formula =
        |f: &str| Command::SampleSet { formula: Some(f.into()), charge: None, solvent: None, exact_mass: None };
    by_hand(&mut desk, formula("C10H14O"));
    assert_eq!(code(by_ai(&mut desk, formula("C10H16O"))), "human_decision");
    let solvent = Command::SampleSet { formula: None, charge: None, solvent: Some("CDCl3".into()), exact_mass: None };
    assert!(by_ai(&mut desk, solvent).is_ok());
    let settings = |time: Option<u32>, long: Option<u8>| Command::SearchSet {
        engine: None,
        time_limit_s: time,
        max_solutions: None,
        long_range: long,
        forbidden_rings: None,
        bredt: None,
        max_combinations: None,
        extra_lsd: None,
    };
    by_hand(&mut desk, settings(Some(77), None));
    assert!(by_ai(&mut desk, settings(None, Some(1))).is_ok());
    assert_eq!(code(by_ai(&mut desk, settings(Some(5), None))), "human_decision");
}

#[test]
fn only_an_ai_that_is_at_work_here_may_act() {
    let mut desk = desk();
    let stranger = Actor::Ai { run: "ai7".into(), model: "test".into() };
    let refused = |r: Result<Receipt, Refusal>| assert_eq!(r.unwrap_err().code, "not_running");
    refused(desk.run(&stranger, atom(30.0, vec![2]), Some("because".into())));
    by_ai(&mut desk, atom(30.0, vec![2])).unwrap();
    // A tool that is still at work after the end of its run, or after another project was opened.
    desk.guard().leave("ai1");
    refused(desk.run(&ai(), atom(31.0, vec![2]), Some("because".into())));
    assert_eq!(desk.state().all::<Atom>().count(), 1);
}

#[test]
fn a_run_that_goes_on_with_another_model_knows_its_own_steps() {
    let mut desk = desk();
    by_ai(&mut desk, atom(30.0, vec![2])).unwrap();
    let other = Actor::Ai { run: "ai1".into(), model: "another".into() };
    assert!(desk.news(&other).is_empty());
    desk.run(&other, atom(31.0, vec![2]), Some("because".into())).unwrap();
}

fn add(kind: LinkKind, a: &[&Id], b: &[&Id], status: LinkStatus, reach: Option<[u8; 2]>) -> Command {
    let ids = |list: &[&Id]| list.iter().map(|i| (*i).clone()).collect();
    Command::LinksAdd { kind, a: ids(a), b: ids(b), status, reach }
}

/// Three atoms and one correlation of each kind, all entered by a person.
fn by_a_person() -> (Desk, [Id; 3], Id, Id) {
    let mut desk = desk();
    let atoms = [60.0, 25.0, 10.0].map(|shift| by_hand(&mut desk, atom(shift, vec![2])).created.remove(0));
    let hmbc = by_hand(&mut desk, hmbc(&atoms[0], &atoms[2])).created.remove(0);
    let cosy = by_hand(&mut desk, add(LinkKind::Cosy, &[&atoms[0]], &[&atoms[1]], LinkStatus::Used, None));
    (desk, atoms, hmbc, cosy.created[0].clone())
}

#[test]
fn what_a_person_set_aside_does_not_come_back_as_something_new() {
    use LinkKind::{Cosy, Hmbc};
    use LinkStatus::{Held, Rejected, Used};
    for how in [Held, Rejected] {
        let (mut desk, [x, y, z], h, c) = by_a_person();
        by_hand(&mut desk, status(&h, how));
        by_hand(&mut desk, status(&c, how));
        for again in [
            add(Hmbc, &[&x], &[&z], Used, None),
            add(Hmbc, &[&x, &y], &[&z], Used, None),
            add(Hmbc, &[&x], &[&z], Used, Some([2, 4])),
            add(Cosy, &[&x], &[&y], Used, None),
            add(Cosy, &[&y], &[&x], Used, None),
        ] {
            assert_eq!(code(by_ai(&mut desk, again.clone())), "human_decision", "{how:?} {again:?}");
        }
        // Other pairs, the other direction of an HMBC, and remembering without using are no answer to it.
        for other in [
            add(Hmbc, &[&y], &[&z], Used, None),
            add(Hmbc, &[&z], &[&x], Used, None),
            add(Hmbc, &[&x], &[&z], Held, None),
        ] {
            by_ai(&mut desk, other).unwrap();
        }
    }
    // Removed: the same pair among alternatives is still the same pair.
    let (mut desk, [x, y, z], h, _) = by_a_person();
    by_hand(&mut desk, Command::LinksRemove { links: vec![h] });
    let again = add(Hmbc, &[&x, &y], &[&z], Used, None);
    assert_eq!(code(by_ai(&mut desk, again.clone())), "human_decision");
    informed(&mut desk);
    desk.guard().agree(Some((ai(), again.clone())));
    by_ai(&mut desk, again).unwrap();
    // Loosened: a second one of the usual reach would take that back.
    let (mut desk, [x, _, z], h, _) = by_a_person();
    let loose = Command::LinksSet { links: vec![h], status: None, a: None, b: None, reach: Some([2, 4]) };
    by_hand(&mut desk, loose);
    assert_eq!(code(by_ai(&mut desk, add(Hmbc, &[&x], &[&z], Used, None))), "human_decision");
}

#[test]
fn the_usual_value_is_a_decision_too_where_it_says_something() {
    let (mut desk, [x, ..], h, _) = by_a_person();
    let loose = Command::LinksSet { links: vec![h], status: None, a: None, b: None, reach: Some([2, 4]) };
    assert_eq!(code(by_ai(&mut desk, loose)), "human_decision");
    let change = |charge: Option<i8>, valence: Option<Vec<u8>>| Command::AtomsSet {
        atom: x.clone(),
        shift: None,
        hydrogens: None,
        hybrid: None,
        charge,
        valence,
        proton_shifts: Some(vec![3.6]),
    };
    assert_eq!(code(by_ai(&mut desk, change(Some(1), None))), "human_decision");
    // What the person left open may be filled in, and a name is not a statement about the compound.
    by_ai(&mut desk, change(None, None)).unwrap();
    by_ai(&mut desk, Command::AtomsName { atom: x.clone(), label: "C-3".into() }).unwrap();

    let nothing = Command::ConclusionDeclare {
        kind: desk_core::model::ConclusionKind::NotEnoughData,
        key: None,
        support: vec![],
        open: vec![],
    };
    let mine = by_hand(&mut desk, nothing.clone()).created.remove(0);
    assert_eq!(code(by_ai(&mut desk, Command::ConclusionWithdraw { conclusion: mine })), "human_decision");
    // A conclusion of the AI would take the place of that of the person.
    assert_eq!(code(by_ai(&mut desk, nothing)), "human_decision");
}
