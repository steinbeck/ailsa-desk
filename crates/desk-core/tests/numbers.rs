//! Numbers in the project file are read back exactly as they were written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::model::{Actor, Atom, Id};
use desk_core::store::Store;

fn open(path: &std::path::Path) -> Desk {
    let store = if path.exists() { Store::open(path) } else { Store::create(path) };
    Desk::new(store.unwrap(), Box::new(|| "2026-12-28T00:00:00Z".into())).unwrap()
}

fn add(shifts: &[f64]) -> Command {
    Command::AtomsAdd {
        element: "C".into(),
        shift: Some(shifts[0]),
        hydrogens: vec![2],
        hybrid: vec![desk_core::model::Hybrid::Sp3],
        proton_shifts: shifts[1..].to_vec(),
        peak: None,
    }
}

/// Without the feature `float_roundtrip` of serde_json about every sixth of these numbers came back with another last
/// digit. That must not happen to measured values, and each journal entry has to match the state it was made from.
#[test]
fn a_project_opened_again_and_again_stays_whole() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("numbers.ailsadesk");
    let mut state = 88_172_645_463_325_252u64;
    let mut shifts = Vec::new();
    for _ in 0..90 * 3 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        shifts.push(state as f64 / u64::MAX as f64 * 220.0);
    }
    let mut desk = open(&path);
    for three in shifts.chunks(3) {
        desk.run(&Actor::Human, add(three), None).unwrap();
    }
    let read = |desk: &Desk| -> Vec<f64> {
        desk.state().all::<Atom>().flat_map(|a| a.shift.into_iter().chain(a.proton_shifts.clone())).collect()
    };
    drop(desk);
    for round in 0..3 {
        let mut desk = open(&path);
        assert!(desk.damage().is_none(), "round {round}: {:?}", desk.damage());
        let ids: Vec<Id> = desk.state().all::<Atom>().map(|a| a.id.clone()).collect();
        for id in ids {
            let change = Command::AtomsSet {
                atom: id,
                shift: None,
                hydrogens: Some(if round % 2 == 0 { vec![2, 3] } else { vec![2] }),
                hybrid: None,
                charge: None,
                valence: None,
                proton_shifts: None,
            };
            desk.run(&Actor::Human, change, None).unwrap();
        }
    }
    let desk = open(&path);
    assert!(desk.damage().is_none(), "{:?}", desk.damage());
    let changed = read(&desk).iter().zip(&shifts).filter(|(a, b)| a != b).count();
    assert_eq!(changed, 0, "numbers that changed");
}
