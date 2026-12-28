//! A wrong structure is put forward and a reviewer is asked: what it is shown is enough to refute it, and its verdict
//! stands beside the conclusion and in the report. The model is a stand-in; whether a real one draws the conclusion shows
//! only a run with a real one, see `ui/dev/review-live.mjs`. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

#[path = "../../desk-app/tests/common/mod.rs"]
mod common;

use common::session;
use desk_ai_check::service::{Options, Reply, Service};
use desk_app::rpc::{Reply as Answer, handle};
use desk_core::command::Command;
use desk_core::model::{AiRun, AiState, Conclusion, Id, Link, LinkKind, LinkStatus, Review, ReviewVerdict};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The structure published with the data; the wrong one is what the case leads to if a weak peak is taken for an
/// ordinary correlation.
const RIGHT: &str = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

#[test]
fn a_wrong_proposal_is_refuted_with_what_the_reviewer_is_shown() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry service is missing");
        return;
    }
    let ask = |method: &str, params: Value| match handle(&s.app, method, params).unwrap() {
        Answer::Json(value) => value,
        Answer::Data(..) => panic!("{method}"),
    };
    s.work_through();
    let (carbon, proton) = (s.atom(107.20).id, s.atom(29.43).id);
    let misleading = {
        let state = s.app.state().unwrap();
        let mut links = state.all::<Link>().filter(|l| l.kind == LinkKind::Hmbc);
        links.find(|l| l.a.contains(&carbon) && l.b.contains(&proton)).unwrap().id.clone()
    };
    let used = LinkStatus::Used;
    s.run(Command::LinksSet { links: vec![misleading.clone()], status: Some(used), a: None, b: None, reach: None })
        .unwrap();
    let run = s.solve();
    s.conclude(&run);
    let wrong = s.app.state().unwrap().all::<Conclusion>().last().cloned().unwrap();
    let smiles = wrong.smiles.clone().unwrap();
    let right = ask("idea", json!({ "text": RIGHT }));
    assert_ne!(right["structure"]["key"].as_str(), wrong.key.as_deref(), "the case has to lead to a wrong structure");

    let finding = "The peak at 2.66 / 107.20 is weak; as a coupling over four bonds another structure fits better.";
    let verdict = json!({ "conclusion": wrong.id, "verdict": "refuted", "why": "One peak carries it.",
        "findings": [{ "text": finding, "refs": [misleading] }] });
    let call = |name: &'static str, input: &Value| (name, input.to_string());
    let looks = [
        call("case_look", &json!({})),
        call("links_look", &json!({})),
        call("hypothesis", &json!({ "structure": RIGHT })),
    ];
    let service = Service::start(
        Options::default(),
        [Reply::Calls(looks.to_vec()), Reply::Calls(vec![call("review_record", &verdict)])],
    );
    let way = json!({ "by": "open_ai", "profile": "ollama", "address": format!("{}/v1", service.address) });
    ask("ai.service.set", json!({ "service": { "name": "Ollama", "way": way, "model": "m" } }));
    let id: Id = serde_json::from_value(ask("ai.review", json!({ "service": "ollama" }))["run"].clone()).unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    let run = loop {
        let run = s.app.state().unwrap().get::<AiRun>(&id).cloned().unwrap();
        if !run.state.is_live() {
            break run;
        }
        assert!(Instant::now() < end, "{run:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(run.state, AiState::Finished);

    // It is told which structure to attack, and what it asks for names the peak the mistake hangs on.
    let asked = service.asked();
    assert!(asked[0].raw.contains(&smiles.replace('\\', "\\\\")), "{}", asked[0].raw);
    let shown = &asked[1].raw;
    assert!(shown.contains("The entries exclude it") && shown.contains("spans 4 bonds"), "{shown}");
    assert!(shown.contains(misleading.as_str()));

    // The verdict stands beside the conclusion. The conclusion itself is left to the person.
    let state = s.app.state().unwrap();
    let review = state.all::<Review>().last().unwrap();
    assert_eq!((&review.of, review.verdict), (&wrong.id, ReviewVerdict::Refuted));
    assert!(!state.get::<Conclusion>(&wrong.id).unwrap().withdrawn);
    assert_eq!(state.get::<Link>(&misleading).unwrap().status, LinkStatus::Used);
    let report = ask("report", json!({}));
    assert_eq!(report["reviews"][0]["verdict"], "refuted");
    assert_eq!(report["reviews"][0]["findings"][0]["text"]["en"], finding);
    let page = desk_app::output::html::document(&s.app, desk_core::text::Language::De, Default::default()).unwrap();
    assert!(page.contains("Es widerspricht den Daten.") && page.contains("2.66 / 107.20"));
}
