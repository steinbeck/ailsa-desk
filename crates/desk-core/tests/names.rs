//! Atoms can carry the numbers of the literature, and keep them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Hybrid, Id};
use desk_core::store::Store;

fn run(desk: &mut Desk, command: Command) -> Result<Vec<Id>, Refusal> {
    desk.run(&Actor::Human, command, None).map(|r| r.created)
}

#[test]
fn a_name_stays_when_the_atoms_are_numbered_anew() {
    let mut desk = Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-01-01T00:00:00Z".into())).unwrap();
    let add = |desk: &mut Desk, shift: f64| {
        let atom = Command::AtomsAdd {
            element: "C".into(),
            shift: Some(shift),
            hydrogens: vec![1],
            hybrid: vec![Hybrid::Sp3],
            proton_shifts: vec![],
            peak: None,
        };
        run(desk, atom).unwrap().remove(0)
    };
    let (a, b, c) = (add(&mut desk, 20.0), add(&mut desk, 30.0), add(&mut desk, 40.0));
    let name = |atom: &Id, label: &str| Command::AtomsName { atom: atom.clone(), label: label.into() };
    let label = |desk: &Desk, id: &Id| desk.state().get::<Atom>(id).unwrap().label.clone();
    // Its own name again is no conflict.
    run(&mut desk, name(&a, " C1 ")).unwrap();
    // `C1` belongs to the first atom already, so the second cannot have it; the first may be called by another name.
    run(&mut desk, name(&b, "C1")).unwrap_err();
    run(&mut desk, name(&a, "C-4a")).unwrap();
    run(&mut desk, name(&b, "C1")).unwrap();
    for bad in ["", "   ", "C\n1", "a name much too long"] {
        assert!(run(&mut desk, name(&c, bad)).is_err(), "{bad:?}");
    }
    run(&mut desk, Command::AtomsRenumber {}).unwrap();
    // The number somebody gave to the second atom is not given to the third as well.
    assert_eq!((label(&desk, &a), label(&desk, &b), label(&desk, &c)), ("C-4a".into(), "C1".into(), "C2".into()));
}
