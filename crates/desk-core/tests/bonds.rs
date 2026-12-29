//! Numbers of bonds, charges, formulas of ions, and equivalent atoms, as somebody enters them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::{Desk, Receipt};
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Hybrid, Id, Link, Origin};
use desk_core::problem_of::pose;
use desk_core::store::Store;
use serde_json::{Value, json};

fn desk() -> Desk {
    Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-12-28T00:00:00Z".into())).unwrap()
}

/// A command as it comes from the interface or an AI.
fn run(desk: &mut Desk, name: &str, args: Value) -> Result<Receipt, Refusal> {
    let command: Command = serde_json::from_value(json!({ "cmd": name, "args": args })).unwrap();
    desk.run(&Actor::Human, command, Some("because".into()))
}

fn add(desk: &mut Desk, element: &str, shift: Option<f64>, hydrogens: &[u8]) -> Id {
    let args = json!({ "element": element, "shift": shift, "hydrogens": hydrogens, "hybrid": ["sp2", "sp3"], "proton_shifts": [] });
    run(desk, "atoms.add", args).unwrap().created.remove(0)
}

fn atom(desk: &Desk, id: &Id) -> Atom {
    desk.state().get::<Atom>(id).unwrap().clone()
}

#[test]
fn a_formula_carries_its_charge() {
    let mut desk = desk();
    let refused = run(&mut desk, "sample.set", json!({ "formula": "C5H9N2" })).unwrap_err();
    assert!(refused.text.en.contains("C5H9N2+") && refused.text.de.contains("C5H9N2+"), "{refused}");
    let done = run(&mut desk, "sample.set", json!({ "formula": "C5H9N2+" })).unwrap();
    assert_eq!((desk.state().sample().formula.as_str(), desk.state().sample().charge), ("C5H9N2", 1));
    assert!(done.text.en.contains("C5H9N2+"), "{}", done.text.en);
    // The charge alone would leave an impossible formula.
    assert!(run(&mut desk, "sample.set", json!({ "charge": 0 })).is_err());
    run(&mut desk, "sample.set", json!({ "formula": "C5H10N2", "charge": 0 })).unwrap();
    assert_eq!((desk.state().sample().formula.as_str(), desk.state().sample().charge), ("C5H10N2", 0));
    // Something else about the substance does not ask for the formula.
    run(&mut desk, "sample.set", json!({ "solvent": "D2O" })).unwrap();
    assert!(run(&mut desk, "sample.set", json!({ "formula": "C5H10N2", "charge": 9 })).is_err());
}

#[test]
fn a_number_of_bonds_brings_its_double_bonds() {
    let mut desk = desk();
    let s = add(&mut desk, "S", None, &[0]);
    assert_eq!(atom(&desk, &s).valence, None);
    assert_eq!(pose(desk.state()).problem.atoms[0].valence, None);

    let done = run(&mut desk, "atoms.set", json!({ "atom": s, "valence": 6 })).unwrap();
    assert!(done.text.en.contains("6 bonds") && done.text.de.contains("6 Bindungen"), "{:?}", done.text);
    let sulfone = atom(&desk, &s);
    let stated = sulfone.valence.unwrap();
    assert_eq!((stated.allowed, stated.basis.en.as_str(), stated.origin), (vec![6], "because", Origin::Human));
    assert_eq!(sulfone.hybrid.allowed, [Hybrid::Sp]);
    let posed = pose(desk.state()).problem.atoms.remove(0);
    assert_eq!((posed.valence, posed.hybrid), (Some(6), vec![1]));

    run(&mut desk, "atoms.set", json!({ "atom": s, "valence": [4] })).unwrap();
    assert_eq!(atom(&desk, &s).hybrid.allowed, [Hybrid::Sp2]);
    // The usual number, said on purpose, is something else than nobody having said anything.
    run(&mut desk, "atoms.set", json!({ "atom": s, "valence": [2] })).unwrap();
    let plain = atom(&desk, &s);
    assert_eq!(plain.valence.unwrap().allowed, [2]);
    assert_eq!(plain.hybrid.allowed, [Hybrid::Sp2, Hybrid::Sp3]);
    assert_eq!(pose(desk.state()).problem.atoms[0].valence, None);

    for (args, what) in [
        (json!({ "atom": s, "valence": [3] }), "2, 4 or 6"),
        (json!({ "atom": s, "valence": [] }), "At least one"),
        (json!({ "atom": s, "valence": [6], "hybrid": ["sp3"] }), "two double bonds"),
        (json!({ "atom": s, "valence": [6], "charge": 1 }), "either a charge or"),
    ] {
        let refused = run(&mut desk, "atoms.set", args).unwrap_err();
        assert!(refused.text.en.contains(what), "{refused}");
    }
    let o = add(&mut desk, "O", None, &[0]);
    assert!(run(&mut desk, "atoms.set", json!({ "atom": o, "valence": [3] })).is_err());
}

#[test]
fn a_nitro_group_can_be_written_in_both_ways() {
    let mut desk = desk();
    let n = add(&mut desk, "N", None, &[0]);
    let o = add(&mut desk, "O", None, &[0]);
    run(&mut desk, "atoms.set", json!({ "atom": n, "valence": [5] })).unwrap();
    assert_eq!(atom(&desk, &n).hybrid.allowed, [Hybrid::Sp, Hybrid::Sp2]);
    assert!(run(&mut desk, "atoms.set", json!({ "atom": n, "charge": 1 })).is_err());
    run(&mut desk, "atoms.set", json!({ "atom": n, "valence": [3], "charge": 1, "hybrid": ["sp2"] })).unwrap();
    run(&mut desk, "atoms.set", json!({ "atom": o, "charge": -1, "hybrid": ["sp3"] })).unwrap();
    let posed = pose(desk.state()).problem;
    assert_eq!(posed.atoms.iter().map(|a| (a.valence, a.charge)).collect::<Vec<_>>(), [(None, 1), (None, -1)]);
}

#[test]
fn projects_with_a_plain_number_are_read() {
    let mut desk = desk();
    let s = add(&mut desk, "S", None, &[0]);
    let mut old = serde_json::to_value(atom(&desk, &s)).unwrap();
    for (before, after) in [(json!(6), Some(vec![6])), (json!(null), None)] {
        old["valence"] = before;
        let read: Atom = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(read.valence.as_ref().map(|c| c.allowed.clone()), after);
        // Written and read once more it is the same.
        let again: Atom = serde_json::from_value(serde_json::to_value(&read).unwrap()).unwrap();
        assert_eq!(again, read);
    }
    old.as_object_mut().unwrap().remove("valence");
    assert_eq!(serde_json::from_value::<Atom>(old).unwrap().valence, None);
}

/// Anethole: the formula has ten carbons, eight signals; each of the CH pairs has one line.
#[test]
fn an_equivalent_atom_is_first_looked_for_among_those_without_a_signal() {
    let mut desk = desk();
    let ch = add(&mut desk, "C", Some(126.85), &[1]);
    let other = add(&mut desk, "C", Some(130.0), &[1]);
    let link = json!({ "kind": "hmbc", "a": [other], "b": [ch], "status": "used", "reach": null });
    let link = run(&mut desk, "links.add", link).unwrap().created.remove(0);
    let known = add(&mut desk, "C", None, &[0, 1, 2, 3]);
    // Everything a person entered is a statement and stays.
    run(&mut desk, "atoms.set_equivalents", json!({ "atom": ch, "count": 2 })).unwrap();
    assert_eq!(desk.state().all::<Atom>().count(), 4);
    run(&mut desk, "atoms.set_equivalents", json!({ "atom": ch, "count": 1 })).unwrap();
    assert_eq!(desk.state().all::<Atom>().count(), 3);

    // The same atom as the app proposes it: nothing is known about it.
    let proposed = Origin::computed("proposal", "formula");
    let blank = |desk: &mut Desk| {
        let work = |tx: &mut desk_core::state::Transaction<'_>| {
            let mut a = tx.get::<Atom>(&known).cloned().unwrap();
            (a.origin, a.hydrogens.origin, a.hybrid.origin) = (proposed.clone(), proposed.clone(), proposed.clone());
            tx.put(a);
            Ok(desk_core::exec::Done::new(desk_core::text::Text::default()))
        };
        desk.record(&Actor::Human, Command::AtomsPropose {}, None, work).unwrap();
    };
    blank(&mut desk);
    let done = run(&mut desk, "atoms.set_equivalents", json!({ "atom": ch, "count": 2 })).unwrap();
    assert!(done.created.is_empty() && done.text.en.contains("C3"), "{:?}", done.text);
    assert_eq!(desk.state().all::<Atom>().count(), 3);
    let (one, two) = (atom(&desk, &ch), atom(&desk, &known));
    assert_eq!((one.label.as_str(), two.label.as_str()), ("C1", "C1'"));
    assert_eq!((two.shift, &two.equivalent, &two.hydrogens.allowed), (Some(126.85), &Some("C1".into()), &vec![1]));
    // The correlation of one is a correlation of "one of these".
    assert_eq!(desk.state().get::<Link>(&link).unwrap().b, [ch.clone(), known.clone()]);

    // The atom somebody pointed at stays when one has to go.
    run(&mut desk, "atoms.set_equivalents", json!({ "atom": known, "count": 1 })).unwrap();
    assert!(desk.state().get::<Atom>(&known).is_some() && desk.state().get::<Atom>(&ch).is_none());
}

/// Two atoms that were given the same line one after the other: said to be equivalent, they are the two, and no third is made.
#[test]
fn atoms_with_the_same_line_become_equivalent_as_they_are() {
    let mut desk = desk();
    let one = add(&mut desk, "C", Some(129.4), &[1]);
    let bare = add(&mut desk, "C", Some(129.4), &[0]);
    let two = add(&mut desk, "C", Some(129.4), &[1]);
    let link = json!({ "kind": "hmbc", "a": [bare], "b": [two], "status": "used", "reach": null });
    let link = run(&mut desk, "links.add", link).unwrap().created.remove(0);
    let done = run(&mut desk, "atoms.set_equivalents", json!({ "atom": one, "count": 2 })).unwrap();
    assert!(done.created.is_empty(), "{:?}", done.text);
    let (one_now, two_now) = (atom(&desk, &one), atom(&desk, &two));
    assert_eq!((one_now.label.as_str(), two_now.label.as_str()), ("C1", "C3"));
    assert_eq!((&one_now.equivalent, &two_now.equivalent), (&Some("C1".into()), &Some("C1".into())));
    // One without hydrogen is not equivalent to a CH, whatever its line.
    assert_eq!(atom(&desk, &bare).equivalent, None);
    assert_eq!(desk.state().get::<Link>(&link).unwrap().b, [one, two]);
}

#[test]
fn the_line_counts_and_not_the_last_digit_of_the_shift() {
    let mut desk = desk();
    let (one, two) = (add(&mut desk, "C", Some(142.8), &[1]), add(&mut desk, "C", Some(142.796), &[1]));
    let line = Id::from("p1");
    let work = |tx: &mut desk_core::state::Transaction<'_>| {
        for id in [&one, &two] {
            let mut a = tx.get::<Atom>(id).cloned().unwrap();
            a.peak = Some(line.clone());
            tx.put(a);
        }
        Ok(desk_core::exec::Done::new(desk_core::text::Text::default()))
    };
    desk.record(&Actor::Human, Command::AtomsPropose {}, None, work).unwrap();
    let done = run(&mut desk, "atoms.set_equivalents", json!({ "atom": one, "count": 2 })).unwrap();
    assert!(done.created.is_empty(), "{:?}", done.text);
    assert_eq!(atom(&desk, &two).equivalent, Some("C1".into()));
}

#[test]
fn an_ion_without_a_charged_atom_is_not_searched() {
    let mut desk = desk();
    run(&mut desk, "sample.set", json!({ "formula": "CH6N+" })).unwrap();
    let c = add(&mut desk, "C", Some(25.3), &[3]);
    let n = add(&mut desk, "N", None, &[2, 3]);
    let why = pose(desk.state()).unlike().expect("something is missing");
    assert!(why.en.contains("charge") && why.en.contains("+1") && why.de.contains("Ladung"), "{why:?}");
    run(&mut desk, "atoms.set", json!({ "atom": n, "charge": 1 })).unwrap();
    assert_eq!(pose(desk.state()).unlike(), None);
    // One charge too many is as wrong as none.
    run(&mut desk, "atoms.set", json!({ "atom": c, "charge": 1 })).unwrap();
    assert!(pose(desk.state()).unlike().unwrap().en.contains("+2"));
}
