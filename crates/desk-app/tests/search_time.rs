//! A search says how long it has been going, keeps to its limit of time, and can be stopped. Without its correlations the
//! example has more structures than anybody can wait for. Needs LSD.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session, settled};
use desk_app::app::{Elapsed, Event, JobState};
use desk_app::rpc::handle;
use desk_app::search::LiveState;
use desk_core::command::Command;
use desk_core::model::{EngineRun, Id, Link, LinkStatus, SearchOutcome};
use desk_core::problem_of::pose;
use serde_json::json;
use std::time::{Duration, Instant};

/// Beyond the limit an engine is told to stop, and what it found is counted and written down.
const GRACE: f64 = 3.0;

/// The atoms of the example and nothing else. The search after each change may take `live` seconds.
fn endless(live: u32) -> Option<Session> {
    let s = session();
    if s.app.places.lsd.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "LSD is missing");
        eprintln!("skipped: LSD is missing");
        return None;
    }
    s.work_through();
    handle(&s.app, "settings.set", json!({ "live": { "seconds": live, "solutions": 50_000 } })).unwrap();
    let links = s.app.state().unwrap().all::<Link>().map(|l| l.id.clone()).collect();
    let limits = json!({ "cmd": "search.set", "args": {
        "engine": null, "time_limit_s": 4, "max_solutions": 200_000, "long_range": null, "forbidden_rings": null,
        "bredt": null, "max_combinations": null, "extra_lsd": null
    } });
    s.run(serde_json::from_value(limits).unwrap()).unwrap();
    // The search before has to be over, or its end is taken for that of the next one.
    settled(&s);
    while s.events.try_recv().is_ok() {}
    s.run(Command::LinksSet { links, status: Some(LinkStatus::Held), a: None, b: None, reach: None }).unwrap();
    Some(s)
}

fn grows(times: &[Elapsed], limit: f64) {
    assert!(times.len() > 1, "{times:?}");
    assert!(times.windows(2).all(|w| w[0].seconds < w[1].seconds), "{times:?}");
    assert!(times.iter().all(|t| (t.limit - limit).abs() < 1e-9), "{times:?}");
}

#[test]
fn the_search_after_a_change_tells_its_time_and_keeps_to_it() {
    let Some(s) = endless(3) else { return };
    let begun = Instant::now();
    let present = pose(&s.app.state().unwrap()).fingerprint();
    let (mut times, mut said) = (Vec::new(), Vec::new());
    let outcome = loop {
        let Event::Live { live } = s.events.recv_timeout(Duration::from_secs(30)).unwrap() else { continue };
        if live.problem != present {
            continue;
        }
        match live.state {
            LiveState::Searching { time, text } => {
                times.push(time);
                said.extend(text);
            }
            LiveState::Done { outcome, seconds, .. } => {
                assert!(seconds < 3.0 + GRACE, "{seconds}");
                break outcome;
            }
            _ => {}
        }
    };
    assert_eq!(outcome, SearchOutcome::TimeLimit);
    assert!(begun.elapsed().as_secs_f64() < 3.0 + 2.0 * GRACE, "{:?}", begun.elapsed());
    grows(&times, 3.0);
    assert!(said.last().unwrap().en.ends_with("so far, before the check"), "{said:?}");
}

fn started(s: &Session) -> Id {
    s.run(Command::SearchStart { long_range: None }).unwrap().remove(0)
}

fn ended(s: &Session, id: &Id) -> (EngineRun, Vec<Elapsed>) {
    let mut times = Vec::new();
    loop {
        if let Event::Job { about, state, .. } = s.events.recv_timeout(Duration::from_secs(30)).unwrap()
            && about.as_ref() == Some(id)
        {
            match state {
                JobState::Running { time, .. } => times.extend(time),
                _ => return (s.app.state().unwrap().get::<EngineRun>(id).unwrap().clone(), times),
            }
        }
    }
}

#[test]
fn a_started_search_keeps_to_the_limit_that_was_set() {
    let Some(s) = endless(1) else { return };
    let run = started(&s);
    let (run, times) = ended(&s, &run);
    assert_eq!(run.outcome, SearchOutcome::TimeLimit);
    assert!((4.0..4.0 + GRACE).contains(&run.seconds), "{}", run.seconds);
    grows(&times, 4.0);
}

#[test]
fn a_started_search_can_be_stopped() {
    let Some(s) = endless(1) else { return };
    let run = started(&s);
    std::thread::sleep(Duration::from_millis(900));
    let asked = Instant::now();
    s.run(Command::SearchCancel { run: run.clone() }).unwrap();
    let (run, _) = ended(&s, &run);
    assert_eq!(run.outcome, SearchOutcome::Cancelled);
    assert!(run.seconds < 4.0 && asked.elapsed().as_secs_f64() < GRACE, "{} {:?}", run.seconds, asked.elapsed());
}
