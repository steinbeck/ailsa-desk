//! What changed from one search to the next, what that did, and the way back. Needs LSD.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_app::rounds::{Round, ShiftKind, list};
use desk_core::command::Command;
use desk_core::model::{EngineRun, Hybrid, Id, Link, LinkKind, LinkStatus, SearchOutcome};
use desk_core::problem_of::pose;
use std::time::{Duration, Instant};

fn ready() -> Option<Session> {
    let s = session();
    if s.app.places.lsd.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "LSD is missing");
        eprintln!("skipped: LSD is missing");
        return None;
    }
    s.work_through();
    Some(s)
}

/// Searches and waits until the candidates are ranked, too.
fn search(s: &Session, long_range: Option<u8>) -> EngineRun {
    let run = s.run(Command::SearchStart { long_range }).unwrap().remove(0);
    let end = Instant::now() + Duration::from_secs(60);
    while s.app.is_busy_with(&run) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    s.app.state().unwrap().get::<EngineRun>(&run).cloned().unwrap()
}

fn status(s: &Session, link: &Id, status: LinkStatus) {
    let links = vec![link.clone()];
    s.run(Command::LinksSet { links, status: Some(status), a: None, b: None, reach: None }).unwrap();
}

fn said(round: &Round) -> Vec<(ShiftKind, &str)> {
    round.changes.iter().map(|c| (c.how, c.text.en.as_str())).collect()
}

#[test]
fn each_search_says_what_changed_and_what_that_did() {
    let Some(s) = ready() else { return };
    let first = search(&s, None);
    // 199.95 ppm is the C=O.
    let (carbon, state) = (s.atom(199.95), s.app.state().unwrap());
    let oxygen = state.all::<desk_core::model::Atom>().find(|a| a.element == "O").cloned().unwrap();
    let hybrid = Some(vec![Hybrid::Sp2]);
    let atom = oxygen.id.clone();
    let none = Command::AtomsSet {
        atom,
        shift: None,
        hydrogens: None,
        hybrid,
        charge: None,
        valence: None,
        proton_shifts: None,
    };
    s.run(none).unwrap();
    s.run(Command::BondsAdd { a: carbon.id.clone(), b: oxygen.id.clone() }).unwrap();
    let second = search(&s, None);
    // The weak peak 2.66 / 107.20, used after some hesitation.
    let (c, h) = (s.atom(107.20).id, s.atom(29.43).id);
    let misleading = s
        .app
        .state()
        .unwrap()
        .all::<Link>()
        .find(|l| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b.contains(&h))
        .unwrap()
        .id
        .clone();
    for wish in [LinkStatus::Rejected, LinkStatus::Held, LinkStatus::Used] {
        status(&s, &misleading, wish);
    }
    let third = search(&s, None);
    let fourth = search(&s, Some(1));

    let rounds = list(&s.app).unwrap();
    assert_eq!(rounds.iter().map(|r| &r.run).collect::<Vec<_>>(), [&first.id, &second.id, &third.id, &fourth.id]);
    assert!(rounds.iter().all(|r| r.outcome == SearchOutcome::Solutions));
    // The first one is compared with an empty project.
    assert!(rounds[0].changes.len() > 40 && rounds[0].gone.is_none() && rounds[0].first_stays.is_none());
    assert!(rounds[0].changes.iter().all(|c| c.how == ShiftKind::Added));
    let bond = format!("bond {}–{}", carbon.label, oxygen.label);
    assert_eq!(
        said(&rounds[1]),
        [(ShiftKind::Changed, &*format!("{}: O, sp2 instead of O, sp2/sp3", oxygen.label)), (ShiftKind::Added, &*bond),]
    );
    // More entries can only take structures away.
    for (now, before) in [(1, 0), (2, 1)] {
        assert_eq!(rounds[now].new, Some(0));
        assert_eq!(rounds[now].gone, Some(rounds[before].structures - rounds[now].structures));
    }
    let [(ShiftKind::Added, name)] = said(&rounds[2])[..] else { panic!("{:?}", rounds[2].changes) };
    assert!(name.starts_with("HMBC") && name.contains("107.") && rounds[2].changes[0].id == Some(misleading.clone()));
    assert_eq!(said(&rounds[3]), [(ShiftKind::Added, "one long-range coupling allowed")]);
    assert!(rounds[3].gone == Some(0) && rounds[3].new > Some(0));
    if s.app.places.chem.is_some() {
        // The misleading peak removes the right structure from the first place; one long coupling brings it back.
        let stays: Vec<Option<bool>> = rounds.iter().map(|r| r.first_stays).collect();
        assert_eq!(stays, [None, Some(true), Some(false), Some(false)]);
    }
    assert_eq!(rounds.iter().map(|r| r.current).collect::<Vec<_>>(), [false, false, true, true]);

    // Back to the second search: the same problem, the same structures, and one step to be undone.
    let before = pose(&s.app.state().unwrap()).fingerprint();
    s.run(Command::RoundsRestore { run: second.id.clone() }).unwrap();
    assert_eq!(pose(&s.app.state().unwrap()).fingerprint(), second.problem);
    let current = |s: &Session| list(&s.app).unwrap().iter().map(|r| r.current).collect::<Vec<_>>();
    assert_eq!(current(&s), [false, true, false, false]);
    let fifth = search(&s, None);
    assert_eq!(fifth.structures, second.structures);
    let last = list(&s.app).unwrap().pop().unwrap();
    assert!(said(&last).contains(&(ShiftKind::Removed, name)), "{:?}", last.changes);
    s.app.change(|desk| desk.undo(&desk_core::model::Actor::Human)).unwrap();
    assert_eq!(pose(&s.app.state().unwrap()).fingerprint(), before);
}

#[test]
fn another_project_is_not_shown_the_searches_of_the_last_one() {
    let Some(s) = ready() else { return };
    search(&s, None);
    search(&s, Some(1));
    // Looking at two of them reads the structures of both.
    let rounds = list(&s.app).unwrap();
    assert!(rounds[1].new > Some(0));
    let few = rounds[0].structures;
    s.app.new_project().unwrap();
    assert!(list(&s.app).unwrap().is_empty());
    s.work_through();
    // The same name r1, but with fewer entries there are more structures.
    let used: Vec<Id> = s
        .app
        .state()
        .unwrap()
        .all::<Link>()
        .filter(|l| l.status == LinkStatus::Used && l.kind == LinkKind::Cosy)
        .map(|l| l.id.clone())
        .collect();
    s.run(Command::LinksSet { links: used, status: Some(LinkStatus::Held), a: None, b: None, reach: None }).unwrap();
    let more = search(&s, None);
    assert!(more.structures > few);
    status(
        &s,
        &s.app.state().unwrap().all::<Link>().find(|l| l.kind == LinkKind::Cosy).unwrap().id.clone(),
        LinkStatus::Used,
    );
    let last = search(&s, None);
    let rounds = list(&s.app).unwrap();
    assert_eq!((rounds[1].gone, rounds[1].new), (Some(more.structures - last.structures), Some(0)));
}
