//! Every kind of conclusion names the search of the present entries, or says that there is none. After a search with other entries
//! or with more allowed, nothing of that one may stand in the report. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session, settled};
use desk_app::output::html::{Paper, document};
use desk_app::output::report::{Report, report};
use desk_app::output::{Export, content};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::exec::Done;
use desk_core::model::{Actor, Conclusion, EngineRun, Id, Link, LinkKind, LinkStatus, Ranking, SearchOutcome};
use desk_core::text::{Language, Text};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const KINDS: [&str; 4] = ["proposal", "undecided", "nothing_fits", "not_enough_data"];

fn ask(s: &Session, method: &str, params: Value) -> Result<Value, String> {
    match handle(&s.app, method, params) {
        Ok(Reply::Json(value)) => Ok(value),
        Ok(Reply::Data(..)) => panic!("no data expected"),
        Err(refusal) => Err(refusal.text.en),
    }
}

fn searched(s: &Session, long_range: Option<u8>) -> Id {
    let run = s.run(Command::SearchStart { long_range }).unwrap().remove(0);
    let end = Instant::now() + Duration::from_secs(60);
    while s.app.is_busy_with(&run) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    run
}

fn turn(s: &Session, carbon: f64, proton_on: f64, status: LinkStatus) {
    let (c, h) = (s.atom(carbon).id, s.atom(proton_on).id);
    let state = s.app.state().unwrap();
    let of = |l: &&Link| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b.contains(&h);
    let link = state.all::<Link>().find(of).unwrap().id.clone();
    s.run(Command::LinksSet { links: vec![link], status: Some(status), a: None, b: None, reach: None }).unwrap();
}

/// The example as a reviewer had it: a search, two with long-range couplings, and then the misleading signal is used. Only
/// searches with other entries are in the record.
fn after_other_searches() -> Option<Session> {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return None;
    }
    s.work_through();
    settled(&s);
    for allowed in [None, Some(1), Some(2)] {
        searched(&s, allowed);
    }
    turn(&s, 107.20, 30.73, LinkStatus::Used);
    settled(&s);
    Some(s)
}

fn declare(s: &Session, kind: &str, run: Option<&Id>) -> Result<(), String> {
    let first = ask(s, "candidates", json!({ "most": 1 }))?["items"][0].clone();
    let key = (kind == "proposal")
        .then(|| format!("{} {}", first["key"].as_str().unwrap(), first["smiles"].as_str().unwrap()));
    let args = json!({
        "kind": kind, "key": key, "support": [{ "text": "As the spectra say.", "refs": [s.atom(199.95).id] }],
        "open": [], "run": run
    });
    ask(s, "run", json!({ "command": { "cmd": "conclusion.declare", "args": args } })).map(|_| ())
}

fn told(s: &Session) -> (Report, String) {
    (report(&s.app).unwrap().0, document(&s.app, Language::En, Paper::A4).unwrap())
}

/// Nothing of a structure or a number, and the reason why.
fn silent(s: &Session, kind: &str) {
    let (said, printed) = told(s);
    assert!(
        said.structure.is_none() && said.place.is_none() && said.complete.is_none() && said.rival.is_none(),
        "{kind}"
    );
    assert!(said.searches.iter().all(|r| !r.basis), "{kind}");
    assert!(printed.contains("There is no search with these entries"), "{kind}");
    assert!(!printed.contains("these are all structures"), "{kind}");
    let file = |export: Export, ending: &str| content(&s.app, &export, ending);
    assert!(file(Export::Structure { key: None }, "svg").is_err(), "{kind}");
    assert!(file(Export::Structures { key: None }, "sdf").is_err(), "{kind}");
    assert!(file(Export::Nmredata { key: None }, "sdf").is_err(), "{kind}");
}

#[test]
fn without_a_search_of_the_present_entries_the_core_refuses() {
    let Some(s) = after_other_searches() else { return };
    for kind in ["proposal", "undecided", "nothing_fits"] {
        let refused = declare(&s, kind, None).expect_err(kind);
        assert!(refused.contains("present entries"), "{kind}: {refused}");
    }
    assert_eq!(s.app.state().unwrap().all::<Conclusion>().count(), 0);
    // That the data do not suffice can be said without a search, and then the report says that there is none.
    declare(&s, "not_enough_data", None).unwrap();
    silent(&s, "not_enough_data");
}

#[test]
fn every_kind_rests_on_the_search_of_the_present_entries() {
    let Some(s) = after_other_searches() else { return };
    let own = searched(&s, None);
    let wider = searched(&s, Some(1));
    let state = s.app.state().unwrap();
    let run = |id: &Id| state.get::<EngineRun>(id).unwrap().clone();
    assert!(run(&own).structures < run(&wider).structures);
    let ranked = state.all::<Ranking>().find(|k| k.run == own).unwrap();
    for kind in KINDS {
        declare(&s, kind, None).unwrap();
        let (said, printed) = told(&s);
        assert_eq!(said.place, Some([1, run(&own).structures]), "{kind}");
        let mean = said.structure.as_ref().unwrap().mean.unwrap();
        assert!((mean - ranked.best[0].mean_deviation).abs() < 1e-6 && mean > 5.0, "{kind}: {mean}");
        assert!(said.searches.iter().all(|r| r.basis == (r.id == own)) && !said.outdated, "{kind}");
        assert!(printed.contains(&format!("no. 1 of {}<", run(&own).structures)), "{kind}");
    }
}

#[test]
fn nothing_fits_names_the_search_that_found_nothing() {
    let Some(s) = after_other_searches() else { return };
    // A contradiction: the strong correlation over four bonds, used as an ordinary one, and rings of the usual sizes forbidden.
    let rings = json!({ "cmd": "search.set", "args": {
        "engine": null, "time_limit_s": null, "max_solutions": null, "long_range": null, "forbidden_rings": [3, 4, 5, 6],
        "bredt": null, "max_combinations": null, "extra_lsd": null
    } });
    s.run(serde_json::from_value(rings).unwrap()).unwrap();
    settled(&s);
    let own = searched(&s, None);
    assert_eq!(s.app.state().unwrap().get::<EngineRun>(&own).unwrap().outcome, SearchOutcome::NoSolution);
    declare_without_candidates(&s, "undecided").expect_err("nothing was found, so nothing is open between structures");
    declare_without_candidates(&s, "nothing_fits").unwrap();
    let (said, printed) = told(&s);
    assert!(said.structure.is_none() && said.place.is_none() && said.complete == Some(true));
    assert!(said.searches.iter().all(|r| r.basis == (r.id == own)));
    assert!(!printed.contains("There is no search with these entries"), "there is one, and it found nothing");
}

fn declare_without_candidates(s: &Session, kind: &str) -> Result<(), String> {
    let args = json!({ "kind": kind, "key": null, "support": [], "open": [], "run": null });
    ask(s, "run", json!({ "command": { "cmd": "conclusion.declare", "args": args } })).map(|_| ())
}

/// Projects of earlier versions: a conclusion without a search, or with whichever was ranked last.
#[test]
fn an_older_conclusion_gets_no_other_search() {
    let Some(s) = after_other_searches() else { return };
    let last = s.app.state().unwrap().all::<Ranking>().last().unwrap().id.clone();
    for ranking in [None, Some(last)] {
        for kind in ["undecided", "nothing_fits", "not_enough_data"] {
            declare(&s, "not_enough_data", None).unwrap();
            s.app
                .change(|desk| {
                    desk.record(&Actor::App, Command::AppRecord { what: "test".into() }, None, |tx| {
                        let standing = tx.all::<Conclusion>().into_iter().find(|c| !c.withdrawn).unwrap().clone();
                        let kind = serde_json::from_value(json!(kind)).unwrap();
                        tx.put(Conclusion { kind, ranking: ranking.clone(), run: None, ..standing });
                        Ok(Done::new(Text::same("as an older version wrote it")))
                    })
                })
                .unwrap();
            silent(&s, kind);
        }
    }
}

/// Without a conclusion the report shows what follows every change, never an old search.
#[test]
fn without_a_conclusion_no_old_search_stands_in() {
    let Some(s) = after_other_searches() else { return };
    let four = ask(&s, "candidates", json!({ "most": 1 })).unwrap()["total"].as_u64().unwrap();
    let (said, _) = told(&s);
    assert_eq!(said.place.map(|p| u64::from(p[1])), Some(four));
    assert!(said.along && !said.outdated);
    ask(&s, "live.switch", json!({ "on": false })).unwrap();
    turn(&s, 107.20, 30.73, LinkStatus::Held);
    turn(&s, 142.80, 107.20, LinkStatus::Held);
    silent(&s, "nothing searched");
}
