//! As much as possible is saved from a damaged project, and nothing false comes in.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::{Clock, Desk};
use desk_core::mend::{Mended, mend};
use desk_core::model::{Actor, Atom, Hybrid, Link, LinkKind, LinkStatus, Note};
use desk_core::refs::{references, refers_to};
use desk_core::store::{FORMAT, Store, StoreError};
use proptest::prelude::*;
use std::path::{Path, PathBuf};

fn clock() -> Clock {
    Box::new(|| "2027-01-01T00:00:00Z".into())
}

fn sample(format: i32) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/format-{format}.ailsadesk"));
    std::fs::read(path).unwrap()
}

/// Puts what is left into a new project and checks what must hold for each of them.
fn saved(damaged: &[u8]) -> Option<(Desk, Mended)> {
    let store = Store::in_memory().unwrap();
    let mended = match mend(damaged, &store, "2027-01-01T00:00:00Z") {
        Ok(mended) => mended,
        Err(StoreError::NotAProject) => return None,
        Err(e) => panic!("{e}"),
    };
    let desk = Desk::new(store, clock()).unwrap();
    assert_eq!(desk.damage(), None, "a mended project is whole");
    assert!(desk.journal().entries().iter().zip(1..).all(|(e, n)| e.step == n));
    for entity in desk.state().entities() {
        for id in references(entity) {
            assert!(desk.state().get_entity(id).is_some() || !refers_to(entity, id), "{} points to {id}", entity.id());
        }
    }
    Some((desk, mended))
}

/// A project file with a chain of atoms and links, long enough for many pages.
fn chain(folder: &Path, atoms: usize) -> PathBuf {
    let path = folder.join("chain.ailsadesk");
    let mut desk = Desk::new(Store::create(&path).unwrap(), clock()).unwrap();
    let mut run = |command| desk.run(&Actor::Human, command, None).unwrap().created.first().cloned();
    let mut last = None;
    for n in 0..atoms {
        let atom = Command::AtomsAdd {
            element: "C".into(),
            shift: Some(10.0 + f64::from(u32::try_from(n).unwrap())),
            hydrogens: vec![1],
            hybrid: vec![Hybrid::Sp3],
            proton_shifts: vec![2.0],
            peak: None,
        };
        let id = run(atom).unwrap();
        if let Some(last) = last {
            let (a, b) = (vec![last], vec![id.clone()]);
            run(Command::LinksAdd { kind: LinkKind::Hmbc, a, b, status: LinkStatus::Used, reach: None });
        }
        last = Some(id);
    }
    path
}

fn without_steps(path: &Path, steps: &[u32]) -> Vec<u8> {
    let copy = path.with_extension("less");
    std::fs::copy(path, &copy).unwrap();
    let db = rusqlite::Connection::open(&copy).unwrap();
    for step in steps {
        db.execute("DELETE FROM journal WHERE step = ?1", [step]).unwrap();
    }
    db.execute_batch("VACUUM").unwrap();
    drop(db);
    std::fs::read(copy).unwrap()
}

#[test]
fn a_sound_file_loses_nothing() {
    for format in 1..=FORMAT {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.ailsadesk");
        std::fs::write(&path, sample(format)).unwrap();
        let original = Desk::new(Store::look(&path).unwrap(), clock()).unwrap();
        let (desk, mended) = saved(&sample(format)).unwrap();
        assert_eq!(desk.state(), original.state());
        let steps = original.journal().last_step();
        assert_eq!(mended, Mended { steps, ..Mended::default() });
        assert_eq!(desk.journal().last_step(), steps + 1, "and a note on what happened");
        assert_eq!(desk.store().lines("ai1", 0).unwrap(), original.store().lines("ai1", 0).unwrap());
        assert_eq!(
            desk.store().artefact("r1", "input.json").unwrap(),
            original.store().artefact("r1", "input.json").unwrap()
        );
    }
}

#[test]
fn a_file_without_its_beginning_gives_what_the_other_pages_hold() {
    let mut bytes = sample(FORMAT);
    bytes[..4096].fill(0);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.ailsadesk");
    std::fs::write(&path, &bytes).unwrap();
    assert!(Store::look(&path).is_err(), "SQLite cannot help here");
    let (desk, mended) = saved(&bytes).unwrap();
    assert_eq!((mended.lost.len(), mended.files.len()), (0, 0));
    assert_eq!(desk.journal().last_step(), mended.steps + 1);
}

#[test]
fn what_later_steps_show_of_a_lost_one_is_restored() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.ailsadesk");
    let mut desk = Desk::new(Store::create(&path).unwrap(), clock()).unwrap();
    let mut run = |command| desk.run(&Actor::Human, command, None).unwrap();
    let note = |text: &str| Command::NotesAdd { about: None, text: text.into() };
    run(note("first"));
    run(note("lost, but changed later"));
    run(note("lost for good"));
    run(Command::NotesSet { note: "t2".into(), text: "changed".into() });
    run(Command::NotesSet { note: "t2".into(), text: "changed again".into() });
    drop(desk);
    let (mut desk, mended) = saved(&without_steps(&path, &[2, 3])).unwrap();
    assert_eq!((mended.steps, &mended.lost[..]), (3, &[2, 3][..]));
    let texts: Vec<_> = desk.state().all::<Note>().map(|n| n.text.clone()).collect();
    assert_eq!(texts, ["first", "changed again"]);
    // The history before is there again as well.
    desk.undo(&Actor::Human).unwrap();
    desk.undo(&Actor::Human).unwrap();
    assert_eq!(desk.state().get::<Note>(&"t2".into()).unwrap().text, "lost, but changed later");
    assert!(desk.journal().entries().last().unwrap().actor == Actor::Human);
    let said = mended.text();
    assert!(said.en.contains("step 2, 3") && said.de.contains("Schritt 2, 3"), "{said:?}");
}

#[test]
fn what_stands_on_something_lost_goes_and_is_counted() {
    let folder = tempfile::tempdir().unwrap();
    let path = chain(folder.path(), 6);
    // Step 4 made the third atom, on which two links stand.
    let (desk, mended) = saved(&without_steps(&path, &[4])).unwrap();
    assert_eq!(desk.state().all::<Atom>().count(), 5);
    assert_eq!(desk.state().all::<Link>().count(), 3);
    assert_eq!(mended.removed.len(), 2);
    assert_eq!(desk.journal().entries().last().unwrap().text, mended.text());
}

#[test]
fn a_changed_value_is_noticed() {
    let folder = tempfile::tempdir().unwrap();
    let path = chain(folder.path(), 4);
    let db = rusqlite::Connection::open(&path).unwrap();
    // One digit of a shift, as a fault of the disk could change it: still a sound database and sound JSON.
    let n =
        db.execute("UPDATE journal SET entry = replace(entry, '\"shift\":11.0', '\"shift\":17.0') WHERE step = 2", []);
    assert_eq!(n.unwrap(), 1);
    drop(db);
    let desk = Desk::new(Store::open(&path).unwrap(), clock()).unwrap();
    assert!(desk.damage().unwrap().contains("checksum"), "{:?}", desk.damage());
    let (desk, mended) = saved(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(mended.lost, [2]);
    assert!(desk.state().all::<Atom>().all(|a| a.shift != Some(17.0)));
}

/// Found by fuzzing: the project put together again did not open.
#[test]
fn a_step_that_says_two_things_about_an_entity_is_lost() {
    let whole = sample(1);
    // Other names of the same length, in a format without checksums. The second one gives an entity two changes in one step.
    for (step, from, to, id) in
        [(15u32, "\"id\":\"ai1\",\"before\"", "\"id\":\"ai0\",\"before\"", "ai0"), (3, "\"p2\"", "\"p1\"", "p1")]
    {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.ailsadesk");
        std::fs::write(&path, &whole).unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        let changed = db.execute("UPDATE journal SET entry = replace(entry, ?1, ?2) WHERE step = ?3", (from, to, step));
        assert_eq!(changed.unwrap(), 1);
        drop(db);
        Store::upgrade(&path).unwrap();
        let desk = Desk::new(Store::open(&path).unwrap(), clock()).unwrap();
        assert!(desk.damage().is_some_and(|d| d.contains(&format!("two things about {id}"))), "{:?}", desk.damage());
        let (_, mended) = saved(&std::fs::read(&path).unwrap()).unwrap();
        assert!(mended.lost.contains(&u64::from(step)), "{mended:?}");
    }
}

#[test]
fn a_file_cut_off_keeps_what_was_before_the_cut() {
    let folder = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(chain(folder.path(), 90)).unwrap();
    let whole = saved(&bytes).unwrap().1.steps;
    let mut before = 0;
    for tenth in 1..10 {
        let Some((_, mended)) = saved(&bytes[..bytes.len() * tenth / 10]) else { continue };
        assert!(mended.steps >= before);
        before = mended.steps;
    }
    assert!(before * 10 >= whole * 8, "{before} of {whole} steps in nine tenths of the file");
}

#[test]
fn nothing_of_a_project_is_not_a_project() {
    for bytes in [Vec::new(), vec![0; 100_000], b"SQLite format 3\0".repeat(500), sample(FORMAT)[..4096].to_vec()] {
        assert!(saved(&bytes).is_none());
    }
}

#[derive(Debug, Clone)]
enum Fault {
    /// Bytes of a stretch replaced by others, as by a bad block.
    Noise(prop::sample::Index, usize, u8),
    /// Single bits.
    Flip(prop::sample::Index, u8),
    /// The end is missing.
    Cut(prop::sample::Index),
    /// A page in the place of another one.
    Swap(prop::sample::Index, prop::sample::Index),
}

fn fault() -> impl Strategy<Value = Fault> {
    let place = any::<prop::sample::Index>;
    prop_oneof![
        3 => (place(), 1usize..9000, any::<u8>()).prop_map(|(at, n, b)| Fault::Noise(at, n, b)),
        4 => (place(), 0u8..8).prop_map(|(at, bit)| Fault::Flip(at, bit)),
        1 => place().prop_map(Fault::Cut),
        2 => (place(), place()).prop_map(|(a, b)| Fault::Swap(a, b)),
    ]
}

fn spoil(bytes: &mut Vec<u8>, fault: &Fault) {
    let n = bytes.len();
    match fault {
        _ if n == 0 => {}
        Fault::Noise(at, length, byte) => {
            let at = at.index(n);
            bytes[at..(at + length).min(n)]
                .iter_mut()
                .enumerate()
                .for_each(|(i, b)| *b = byte.wrapping_mul(i as u8 | 1));
        }
        Fault::Flip(at, bit) => bytes[at.index(n)] ^= 1 << bit,
        Fault::Cut(at) => bytes.truncate(at.index(n)),
        Fault::Swap(a, b) => {
            let page = |i: &prop::sample::Index| i.index(n.div_ceil(4096)) * 4096;
            let from = bytes[page(a)..(page(a) + 4096).min(n)].to_vec();
            let to = page(b);
            let length = from.len().min(n - to);
            bytes[to..to + length].copy_from_slice(&from[..length]);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// Whatever happens to the file: no crash, the result is whole, and no step says anything it did not say before.
    #[test]
    fn faults_never_bring_anything_false(faults in prop::collection::vec(fault(), 1..6)) {
        let original = saved(&sample(FORMAT)).unwrap().0;
        let mut bytes = sample(FORMAT);
        for f in &faults {
            spoil(&mut bytes, f);
        }
        // The ordinary way of opening may refuse, but must not crash either.
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.ailsadesk");
        std::fs::write(&path, &bytes).unwrap();
        if let Ok(store) = Store::look(&path) {
            let _ = store.check();
            if let Ok(desk) = Desk::new(store, clock()) {
                for (found, true_one) in desk.journal().entries().iter().zip(original.journal().entries()) {
                    prop_assert_eq!(found, true_one);
                }
            }
        }
        if let Some((desk, mended)) = saved(&bytes) {
            for step in 1..desk.journal().last_step() {
                if !mended.lost.contains(&u64::from(step)) {
                    let (found, true_one) = (desk.journal().entry(step).unwrap(), original.journal().entry(step).unwrap());
                    prop_assert_eq!(&found.text, &true_one.text);
                    let after = |e: &desk_core::journal::Entry| e.changes.iter().map(|c| c.after.clone()).collect::<Vec<_>>();
                    prop_assert_eq!(after(found), after(true_one));
                }
            }
        }
    }
}
