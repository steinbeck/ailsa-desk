//! Whether the answer stays the same when correlations reach further. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_app::app::{Event, JobState};
use desk_app::checks::{Check, CheckKind, Weight};
use desk_app::rpc::{Reply, handle};
use desk_app::stability::{Stability, look, start};
use desk_core::command::Command;
use desk_core::model::{Actor, EngineRun, Id, Link, LinkKind, LinkStatus, SearchOutcome};
use desk_core::problem_of::pose;
use serde_json::json;
use std::time::{Duration, Instant};

const RIGHT: &str = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

fn ready() -> Option<Session> {
    let s = session();
    if s.app.places.lsd.is_none() || s.app.places.chem.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "LSD or the chemistry service is missing");
        eprintln!("skipped: LSD or the chemistry service is missing");
        return None;
    }
    s.work_through();
    settled(&s);
    Some(s)
}

/// The result of the present entries is there.
fn settled(s: &Session) {
    s.app.live.once(&s.app);
    let wanted = pose(&s.app.state().unwrap()).fingerprint();
    let end = Instant::now() + Duration::from_secs(60);
    while s.app.live.now().is_none_or(|(live, _)| live.problem != wanted) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn long_range_check(s: &Session) -> Check {
    let Reply::Json(list) = handle(&s.app, "checks", json!({})).unwrap() else { panic!("no data expected") };
    let list: Vec<Check> = serde_json::from_value(list).unwrap();
    list.into_iter().find(|c| c.kind == CheckKind::LongRangeChanges).unwrap()
}

fn misleading(s: &Session) -> Id {
    let (c, h) = (s.atom(107.20).id, s.atom(29.43).id);
    let state = s.app.state().unwrap();
    let there = |l: &&Link| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b.contains(&h);
    state.all::<Link>().find(there).unwrap().id.clone()
}

fn set(s: &Session, link: &Id, status: LinkStatus) {
    let links = vec![link.clone()];
    s.run(Command::LinksSet { links, status: Some(status), a: None, b: None, reach: None }).unwrap();
    settled(s);
}

/// Starts the job and waits for its end; returns how it ended and the progress told.
fn run(s: &Session) -> (JobState, Vec<(u64, u64)>) {
    start(&s.app, &Actor::Human).unwrap();
    let mut told = Vec::new();
    let end = Instant::now() + Duration::from_secs(100);
    loop {
        let event = s.events.recv_timeout(end.saturating_duration_since(Instant::now())).expect("the job ends");
        let Event::Job { kind, state, .. } = event else { continue };
        match state {
            _ if kind != "stability" => {}
            JobState::Running { done, total: Some(of), .. } => told.push((done, of)),
            JobState::Running { .. } => {}
            ended => return (ended, told),
        }
    }
}

fn now(s: &Session) -> Stability {
    look(&s.app, &s.app.state().unwrap()).unwrap()
}

#[test]
fn a_misleading_peak_makes_the_answer_unstable_and_without_it_the_first_stays() {
    let Some(s) = ready() else { return };
    let before = now(&s);
    assert_eq!(before.stages.iter().map(|s| s.outcome.is_some()).collect::<Vec<_>>(), [true, false, false]);
    let (ended, told) = run(&s);
    assert!(matches!(ended, JobState::Finished), "{ended:?}");
    assert!(told.contains(&(0, 2)) && told.contains(&(1, 2)), "{told:?}");
    let stable = now(&s);
    let [zero, one, two] = &stable.stages[..] else { panic!("{stable:?}") };
    assert!(zero.structures < one.structures && one.structures < two.structures);
    for stage in [one, two] {
        assert_eq!((stage.outcome, stage.complete), (Some(SearchOutcome::Solutions), true));
        assert_eq!((stage.stays, stage.place), (Some(true), Some(1)));
        assert_eq!(stage.first.as_ref().unwrap().smiles, RIGHT);
        assert!(stage.long.is_empty(), "the right structure needs none: {:?}", stage.long);
    }
    // The searches are kept, so nothing is left to do.
    let runs = s.app.state().unwrap().all::<EngineRun>().count();
    start(&s.app, &Actor::Human).unwrap();
    assert_eq!(s.app.state().unwrap().all::<EngineRun>().count(), runs);
    let said = long_range_check(&s);
    assert!(said.weight == Weight::Note && said.text.en.starts_with("If 2 correlations"), "{said:?}");
    assert!(said.next.is_none());

    // With the misleading peak in use one long correlation brings the right structure back.
    let peak = misleading(&s);
    set(&s, &peak, LinkStatus::Used);
    assert!(now(&s).stages[1].outcome.is_none(), "other entries, other searches");
    assert!(matches!(run(&s).0, JobState::Finished));
    let unstable = now(&s);
    assert_ne!(unstable.stages[0].first.as_ref().unwrap().smiles, RIGHT);
    let one = &unstable.stages[1];
    assert_eq!(one.stays, Some(false));
    assert!(one.place.is_some_and(|p| p > 1), "{:?}", one.place);
    assert_eq!(one.first.as_ref().unwrap().smiles, RIGHT);
    assert_eq!(one.long.iter().map(|l| &l.id).collect::<Vec<_>>(), [&peak]);
    let said = long_range_check(&s);
    assert!(said.weight == Weight::Objection && said.text.en.starts_with("If one correlation"), "{said:?}");
}

#[test]
fn a_cancelled_job_leaves_no_answer_and_some_cases_have_no_question() {
    let Some(s) = ready() else { return };
    start(&s.app, &Actor::Human).unwrap();
    let mut job = None;
    let ended = loop {
        let Event::Job { job: number, kind, state, .. } = s.events.recv_timeout(Duration::from_secs(60)).unwrap()
        else {
            continue;
        };
        match state {
            JobState::Running { .. } if kind == "stability" && job.is_none() => {
                job = Some(number);
                s.app.cancel_job(number);
            }
            JobState::Running { .. } => {}
            ended if kind == "stability" => break ended,
            _ => {}
        }
    };
    assert!(matches!(ended, JobState::Cancelled), "{ended:?}");
    // The search that was going on ended at once, and none was started after it.
    let state = s.app.state().unwrap();
    assert_eq!(state.all::<EngineRun>().map(|r| r.outcome).collect::<Vec<_>>(), [SearchOutcome::Cancelled]);
    assert!(now(&s).stages[1..].iter().all(|s| s.outcome.is_none()));

    let set = |long_range, engine: Option<&str>| Command::SearchSet {
        engine: engine.map(str::to_owned),
        time_limit_s: None,
        max_solutions: None,
        long_range,
        forbidden_rings: None,
        bredt: None,
        max_combinations: None,
        extra_lsd: None,
    };
    s.run(set(Some(1), None)).unwrap();
    assert!(now(&s).refused.unwrap().en.contains("already allow"));
    assert_eq!(start(&s.app, &Actor::Human).unwrap_err().code, "invalid");
    s.run(set(Some(0), None)).unwrap();
    assert!(now(&s).refused.is_none());
    let state = s.app.state().unwrap();
    let links: Vec<Id> = state.all::<Link>().filter(|l| l.kind == LinkKind::Hmbc).map(|l| l.id.clone()).collect();
    s.run(Command::LinksSet { links, status: Some(LinkStatus::Held), a: None, b: None, reach: None }).unwrap();
    assert!(now(&s).refused.unwrap().en.contains("No HMBC"));
}

/// Whoever presses "2–3 bonds" says that the correlation is an ordinary one, not that it can never be longer.
#[test]
fn the_usual_reach_chosen_by_hand_is_the_usual_reach() {
    let Some(s) = ready() else { return };
    let peak = misleading(&s);
    set(&s, &peak, LinkStatus::Used);
    run(&s);
    let plain = now(&s);
    let problem = pose(&s.app.state().unwrap()).fingerprint();
    set(&s, &peak, LinkStatus::Held);
    let usual = Command::LinksSet {
        links: vec![peak.clone()],
        status: Some(LinkStatus::Used),
        a: None,
        b: None,
        reach: Some([2, 3]),
    };
    s.run(usual).unwrap();
    assert_eq!(s.app.state().unwrap().get::<Link>(&peak).unwrap().reach, None, "written down, it would mean more");
    settled(&s);
    assert_eq!(pose(&s.app.state().unwrap()).fingerprint(), problem, "the same entries, another problem");
    let chosen = now(&s);
    let numbers = |s: &Stability| s.stages.iter().map(|s| (s.structures, s.stays)).collect::<Vec<_>>();
    assert_eq!(numbers(&chosen), numbers(&plain));
    assert_eq!(chosen.stages[1].first.as_ref().unwrap().smiles, RIGHT);

    // A project of an earlier version has it written down.
    let state = s.app.state().unwrap();
    let old = Link { reach: Some([2, 3]), ..state.get::<Link>(&peak).unwrap().clone() };
    let record = |desk: &mut desk_core::desk::Desk| {
        desk.record(&Actor::App, Command::AppRecord { what: "old".into() }, None, |tx| {
            tx.put(old.clone());
            Ok(desk_core::exec::Done::new(desk_core::text::Text::same("old")))
        })
    };
    s.app.change(record).unwrap();
    assert_eq!(pose(&s.app.state().unwrap()).fingerprint(), problem);

    // One that really has a reach of its own is said to stand apart.
    let four = Command::LinksSet { links: vec![peak.clone()], status: None, a: None, b: None, reach: Some([2, 4]) };
    s.run(four).unwrap();
    settled(&s);
    let own = serde_json::to_value(now(&s)).unwrap()["own"].clone();
    assert_eq!((own[0]["id"].as_str(), own[0]["reach"].clone()), (Some(peak.as_str()), json!([2, 4])));
}
