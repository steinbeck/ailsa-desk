//! What a run does with the user: pausing, asking, taking over, news. Shown with one provider; it is the same for all.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::{RunEvent, StopCause, Verdict};
use desk_ai_check::service::{Options, Reply, Service};
use desk_ai_check::stage::{Stage, claude_api, human_wish, plan};
use desk_core::model::AiState;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(60);

fn state() -> Reply {
    Reply::Calls(vec![("project_state", "{}".into())])
}

#[test]
fn a_pause_holds_the_next_tool_and_nothing_is_lost() {
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![("engine_run", r#"{"ms":300}"#.into())]), state(), Reply::Text("Done.")],
    );
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.pause();
    assert_eq!(run.state(), AiState::Paused);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(stage.bench.names(), ["engine.run"], "what runs is finished, the next step waits");
    assert_eq!(service.asked().len(), 1, "no request while paused");
    run.go_on();
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert_eq!(stage.bench.names(), ["engine.run", "project.state"]);
    assert_eq!(stage.states(), [AiState::Running, AiState::Paused, AiState::Running, AiState::Finished]);
}

#[test]
fn a_question_waits_for_the_answer() {
    let ask = Reply::Calls(vec![("ask_user", r#"{"question":"Is it from a plant?"}"#.into())]);
    let service = Service::start(Options::default(), [ask]);
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_for_state(&AiState::Asking { question: "Is it from a plant?".into(), wants: None });
    run.say("From sage.");
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert!(service.asked()[1].raw.contains("The user answers: From sage."));
    assert!(stage.transcript().contains("\"line\":\"answer\",\"text\":\"From sage.\""));

    // A reviewer has nobody to ask.
    let service = Service::start(Options::default(), []);
    let mut silent = plan("claude-opus-5-6");
    silent.may_ask = false;
    Stage::default().play(claude_api(&service.address), silent);
    assert!(!service.asked()[0].raw.contains("ask_user"));
}

#[test]
fn a_message_and_the_news_reach_the_model_with_the_next_result() {
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![("engine_run", r#"{"ms":300}"#.into())]), Reply::Text("I see.")],
    );
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.say("Mind the ring strain.");
    *stage.news.lock().unwrap() = Some("Link 0.93/163.11 is now held back.".into());
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    service.audit().unwrap();
    let last = service.asked()[1].body["messages"][2]["content"].clone();
    assert!(last[0]["content"][0]["text"].as_str().unwrap().ends_with("Link 0.93/163.11 is now held back."));
    assert!(last[1]["text"].as_str().unwrap().ends_with("Mind the ring strain."));
    assert!(stage.events.lock().unwrap().contains(&RunEvent::Delivered { text: "Mind the ring strain.".into() }));
}

#[test]
fn taking_over_and_handing_back_starts_another_turn_if_the_model_had_finished() {
    let service = Service::start(
        Options::default(),
        [Reply::Slow { pieces: 10, pause: Duration::from_millis(30) }, state(), Reply::Text("Now I agree.")],
    );
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_until("text", |e| e.iter().any(|e| matches!(e, RunEvent::Text { .. })));
    run.take_over();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!((run.state(), run.ended()), (AiState::TakenOver, None), "the model is done, the run is not");
    *stage.news.lock().unwrap() = Some("C-9 is now CH.".into());
    run.hand_back(Some("Please check C-9.".into()));
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    let said = service.asked()[1].body["messages"][2]["content"][0]["text"].as_str().unwrap().to_owned();
    for part in ["hands it back", "C-9 is now CH.", "Please check C-9."] {
        assert!(said.contains(part), "{part} is missing in: {said}");
    }
    assert_eq!(stage.states(), [AiState::Running, AiState::TakenOver, AiState::Running, AiState::Finished]);
}

#[test]
fn handing_back_while_the_model_is_still_speaking_is_not_missed() {
    let slow = Reply::Slow { pieces: 20, pause: Duration::from_millis(30) };
    let service = Service::start(Options::default(), [slow, Reply::Text("Now I agree.")]);
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_until("text", |e| e.iter().any(|e| matches!(e, RunEvent::Text { .. })));
    run.take_over();
    *stage.news.lock().unwrap() = Some("C-9 is now CH.".into());
    run.hand_back(None);
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert_eq!(service.asked().len(), 2, "it goes on after its answer");
    let said = service.asked()[1].body["messages"][2]["content"][0]["text"].as_str().unwrap().to_owned();
    assert!(said.contains("hands it back") && said.contains("C-9 is now CH."), "{said}");
}

#[test]
fn stopping_stops_the_tool_under_way() {
    let service = Service::start(Options::default(), [Reply::Calls(vec![("engine_run", r#"{"ms":60000}"#.into())])]);
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.stop();
    assert_eq!(run.wait(Duration::from_secs(3)), Some(StopCause::Stopped));
    let transcript = stage.transcript();
    assert!(transcript.contains("\"text\":\"Stopped.\""), "the tool noticed: {transcript}");
}

#[test]
fn raising_a_limit_lets_a_paused_run_go_on() {
    let service = Service::start(Options::default(), [state(), state()]);
    let stage = Stage::default();
    let mut tight = plan("claude-opus-5-6");
    tight.limit_tokens = Some(10);
    let run = stage.start(claude_api(&service.address), tight);
    run.pause();
    run.set_limits(None, None);
    run.go_on();
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
}

/// A run that is cut off at its limit has declared nothing. So it hears once, in time, that little is left.
#[test]
fn near_its_limit_a_run_is_told_once() {
    let calls = || [state(), state(), state(), state()];
    let service = Service::start(Options::default(), calls());
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert!(!service.asked().iter().any(|a| a.raw.contains("[Limit]")), "without a limit there is nothing to say");
    let each = run.usage().counted() / service.asked().len() as u64;

    let service = Service::start(Options::default(), calls());
    let stage = Stage::default();
    let mut tight = plan("claude-opus-5-6");
    // After the second request nine tenths of it are used, and the third is just possible.
    tight.limit_tokens = Some(each * 2 * 10 / 9);
    stage.play(claude_api(&service.address), tight);
    let asked = service.asked();
    let said = asked.last().unwrap().raw.matches("[Limit]").count();
    assert_eq!(said, 1, "{}", asked.last().unwrap().raw);
    assert!(!asked[1].raw.contains("[Limit]"), "not before it is nearly over");
}

#[test]
fn an_answer_begins_only_when_the_news_have_been_sent() {
    let both = Reply::Calls(vec![("project_state", "{}".into()), ("links_set", r#"{"id":"l1"}"#.into())]);
    let service = Service::start(Options::default(), [both, Reply::Text("I see.")]);
    let stage = Stage::default();
    *stage.news.lock().unwrap() = None;
    let host = stage.host();
    // The user changes something while the first of two parallel calls is carried out.
    let (news, bench) = (stage.news.clone(), stage.bench.clone());
    let mut changed = host.clone();
    let give = host.news.clone();
    changed.news = std::sync::Arc::new(move || {
        if bench.names() == ["project.state"] {
            *news.lock().unwrap() = Some("Something changed.".into());
        }
        give()
    });
    let run = stage.engine.start(claude_api(&service.address), plan("claude-opus-5-6"), changed, "Solve this.");
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert_eq!(
        *stage.order.lock().unwrap(),
        ["turn", "news", "turn"],
        "the second call still rests on the old picture"
    );
    assert_eq!(stage.bench.names(), ["project.state", "links.set"]);
}

#[test]
fn the_app_may_answer_for_a_tool_that_does_not_exist() {
    let asks = Reply::Calls(vec![("search_database\u{7}", "{}".into()), ("other", "{}".into())]);
    let service = Service::start(Options::default(), [asks]);
    let stage = Stage::default();
    assert_eq!(stage.play(claude_api(&service.address), plan("claude-opus-5-6")), StopCause::Finished);
    let results = service.asked()[1].body["messages"][2]["content"].clone();
    assert_eq!(results[0]["content"][0]["text"], "There is no database here.");
    assert!(results[1]["content"][0]["text"].as_str().unwrap().contains("Available:"));
    assert_eq!(*stage.bench.calls.lock().unwrap(), [("unknown".to_owned(), "search_database".into())]);
}

#[test]
fn what_a_person_decided_is_changed_only_with_their_agreement() {
    let wants = || Reply::Calls(vec![("links_set", r#"{"id":"human"}"#.into())]);
    let asking = AiState::Asking { question: "The user decided this.".into(), wants: Some(Box::new(human_wish())) };
    let service = Service::start(Options::default(), [wants(), wants()]);
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_for_state(&asking);
    // Something the user writes meanwhile is a message and no agreement.
    run.say("Yes, the weather is fine.");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(run.state(), asking);
    assert!(run.decide(Verdict::Declined(Some("It is real.".into()))));
    let twice = |s: &[AiState]| s.iter().filter(|s| **s == asking).count() == 2;
    let begun = std::time::Instant::now();
    while !twice(&stage.states()) && begun.elapsed() < LONG {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(run.decide(Verdict::Agreed));
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert!(!run.decide(Verdict::Agreed), "nothing is asked any more");
    let asked = service.asked();
    assert!(asked[1].raw.contains("Not wanted: It is real.") && asked[1].raw.contains("the weather is fine"));
    assert!(asked[2].raw.contains("Changed as agreed."));

    // A reviewer cannot ask, and a run that is stopped does not wait for an answer.
    let service = Service::start(Options::default(), [wants()]);
    let mut silent = plan("claude-opus-5-6");
    silent.may_ask = false;
    assert_eq!(Stage::default().play(claude_api(&service.address), silent), StopCause::Finished);
    assert!(service.asked()[1].raw.contains("Nobody to ask."));
    let service = Service::start(Options::default(), [wants()]);
    let stage = Stage::default();
    let run = stage.start(claude_api(&service.address), plan("claude-opus-5-6"));
    stage.wait_for_state(&asking);
    run.stop();
    assert_eq!(run.wait(Duration::from_secs(3)), Some(StopCause::Stopped));
}
