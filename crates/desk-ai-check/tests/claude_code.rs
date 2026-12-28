//! Claude Code as a program beside the app, played by `fake-claude`, with the real bridge between them. Runs on every
//! system. Every state a run can end in is reached here once.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::mcp::{Client, Decision, Front, Reception};
use desk_ai::provider::claude_code::{ClaudeCode, Settings};
use desk_ai::{CostBasis, Limit, Past, Provider, RunEvent, StopCause, Tools};
use desk_ai_check::stage::{Stage, instructions, plan};
use desk_core::model::AiState;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const MODEL: &str = "claude-opus-5-6";
const LONG: Duration = Duration::from_secs(30);

/// Nobody comes from outside in these tests.
struct Nobody;
impl Reception for Nobody {
    fn tools(&self, _: &Client) -> Arc<dyn Tools> {
        panic!("a visitor")
    }
    fn admit(&self, _: &Client, _: Decision) {
        panic!("a visitor")
    }
}

struct Play {
    stage: Stage,
    folder: tempfile::TempDir,
    _front: Arc<Front>,
    provider: Arc<dyn Provider>,
}

impl Play {
    fn new(script: &Value) -> Self {
        let stage = Stage::default();
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str| folder.path().join(name);
        std::fs::write(file("script.json"), script.to_string()).unwrap();
        let front = Front::open(&stage.engine, &file("data"), Arc::new(Nobody)).unwrap();
        let settings = Settings {
            program: Some(PathBuf::from(env!("CARGO_BIN_EXE_fake-claude"))),
            bridge: (PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge")), vec!["unused".into()]),
            extra: vec![
                ("FAKE_CLAUDE".into(), file("script.json").into()),
                ("FAKE_CLAUDE_LOG".into(), file("log.jsonl").into()),
            ],
        };
        let provider = Arc::new(ClaudeCode::new(settings, front.clone()));
        Self { stage, folder, _front: front, provider }
    }

    fn turns(turns: &Value) -> Self {
        Self::new(&json!({ "turns": turns }))
    }

    fn run(&self) -> StopCause {
        self.stage.play(self.provider.clone(), plan(MODEL))
    }

    fn log(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.folder.path().join("log.jsonl")).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn told(&self) -> Vec<String> {
        let log = self.log();
        let texts = log.iter().filter_map(|l| l["input"]["message"]["content"].as_str());
        texts.map(str::to_owned).collect()
    }
}

#[test]
fn a_run_uses_our_tools_and_reports_what_it_costs() {
    let play = Play::turns(&json!([[
        { "line": { "type": "rate_limit_event", "rate_limit_info": { "status": "allowed", "isUsingOverage": false,
            "unifiedWindows": { "seven_day": { "utilization": 0.68, "resetsAt": 1_798_513_200 } } } } },
        { "text": "First I look." },
        { "call": "view_picture", "input": {} },
        { "call": "links_set", "input": { "id": "l1" } },
        { "text": "It is camphor." },
        { "result": { "model_usage_since_last_result": { MODEL: { "costUSD": 0.02 } } } }
    ]]));
    assert_eq!(play.run(), StopCause::Finished);
    assert_eq!(play.stage.bench.names(), ["view.picture", "links.set"]);
    assert_eq!(*play.stage.order.lock().unwrap(), ["turn"; 4], "one for each answer");
    assert_eq!(play.stage.shown(), "First I look.|It is camphor.");
    let events = play.stage.events.lock().unwrap().clone();
    let last = events.iter().rev().find_map(|e| match e {
        RunEvent::Usage { usage } => Some(usage.clone()),
        _ => None,
    });
    let usage = last.unwrap();
    assert_eq!((usage.requests, usage.output_tokens, usage.cache_write_tokens), (4, 200, 2000));
    assert!((usage.cost_usd.unwrap() - 0.02).abs() < 1e-9, "the program's own figure counts: {usage:?}");
    assert_eq!(usage.basis, CostBasis::ListPrice, "covered by the plan");
    let plan =
        events.iter().find_map(|e| if let RunEvent::Plan { plan } = e { Some(plan.clone()) } else { None }).unwrap();
    assert_eq!(
        (plan.window.as_str(), plan.used, plan.resets_at.as_deref()),
        ("seven_day", Some(0.68), Some("2026-12-29T03:00:00Z"))
    );
    // The picture arrives at the client as a picture.
    let results: Vec<Value> = play.log().into_iter().filter(|l| l.get("result").is_some()).collect();
    assert_eq!(results[0]["result"]["content"][1]["type"], "image");
    let transcript = play.stage.transcript();
    for part in ["\"line\":\"session\"", "\"call\":\"toolu_2\"", "It is camphor.", "\"strategy\":\"test-1\""] {
        assert!(transcript.contains(part), "{part}");
    }
    assert!(!transcript.contains("ada@example.org"), "nothing about the account is written down");
}

#[test]
fn the_program_is_started_alone_with_our_tools() {
    let play = Play::turns(&json!([]));
    assert_eq!(play.run(), StopCause::Finished);
    let log = play.log();
    let start = &log[0];
    let arguments: Vec<&str> = start["arguments"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let after = |name: &str| arguments.iter().position(|a| *a == name).map(|i| arguments[i + 1]);
    assert_eq!(after("--tools"), Some(""));
    assert_eq!(after("--setting-sources"), Some(""), "a plan needs no settings of the user");
    assert_eq!(after("--allowedTools"), Some("mcp__ailsa__*"));
    assert_eq!((after("--permission-mode"), after("--permission-prompts")), (Some("dontAsk"), Some("none")));
    assert_eq!(after("--model"), Some(MODEL));
    for switch in ["--strict-mcp-config", "--disable-slash-commands", "--no-chrome", "--verbose"] {
        assert!(arguments.contains(&switch), "{switch}");
    }
    assert!(!arguments.contains(&"--bare"), "would shut out plans");
    assert!(!arguments.contains(&"--fallback-model"));
    assert_eq!(start["system"], instructions());
    assert!(!arguments.iter().any(|a| a.contains("You determine")), "instructions are not on the command line");
    let pass = "AILSA_DESK_PASS";
    assert!(!arguments.iter().any(|a| a.contains(pass)), "nor is the pass");
    let settings: Value = serde_json::from_str(start["settings"].as_str().unwrap()).unwrap();
    assert_eq!((&settings["disableAllHooks"], &settings["switchModelsOnFlag"]), (&json!(true), &json!(false)));
    assert_eq!(start["environment"]["CLAUDE_CODE_DISABLE_CLAUDE_MDS"], "1");
    assert_eq!(start["environment"]["CLAUDE_CODE_DISABLE_REFUSAL_FALLBACK"], "1");
    let folder = start["folder"].as_str().unwrap();
    assert!(folder.contains("ailsa-desk-agent") && std::fs::read_dir(folder).unwrap().count() == 0, "{folder}");
}

#[test]
fn a_key_helper_is_not_shut_out_and_money_is_called_money() {
    let play = Play::new(&json!({ "account": { "loggedIn": true, "authMethod": "api_key_helper" } }));
    let ready = play.stage.engine.check(play.provider.as_ref()).unwrap();
    assert!(ready.billed && ready.plan.is_none());
    assert_eq!(play.run(), StopCause::Finished);
    let start = play.log()[0]["arguments"].to_string();
    assert!(start.contains("\"--setting-sources\",\"user\""), "{start}");
    assert!(
        play.stage
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, RunEvent::Usage { usage } if usage.basis == CostBasis::Billed))
    );
}

/// An ending as Claude Code reports it.
fn ending(error: &Value) -> Value {
    json!([[{ "text": "Let me see." }, { "result": error }]])
}

#[test]
fn every_failure_has_its_own_ending() {
    let not_ready = |c: &StopCause| AiState::NotReady { text: c.explain() };
    let error = |status: Option<u16>, kind: &str, text: &str| {
        json!({ "is_error": true, "stop_reason": "stop_sequence", "terminal_reason": "api_error", "api_error_status": status,
                "api_error": kind, "result": text })
    };
    let refused = json!([[
        { "line": { "type": "system", "subtype": "model_refusal_no_fallback", "api_refusal_category": "bio",
                    "api_refusal_explanation": "This request was flagged." } },
        { "result": { "is_error": true, "stop_reason": "refusal", "terminal_reason": "api_error" } }
    ]]);
    let quota = json!([[
        { "line": { "type": "rate_limit_event", "rate_limit_info": { "status": "rejected", "resetsAt": 1_798_463_381,
                    "rateLimitType": "five_hour" } } },
        { "result": error(Some(429), "usage_limit_reached", "You've hit your 5-hour limit") }
    ]]);
    let at = Some("2026-12-28T13:09:41Z".to_owned());
    let flagged =
        StopCause::Refused { category: Some("bio".into()), explanation: Some("This request was flagged.".into()) };
    let busy = StopCause::Unavailable { status: Some(529) };
    let unknown = StopCause::NoSuchModel { model: MODEL.into() };
    let cases: Vec<(&str, Value, StopCause, AiState)> = vec![
        (
            "refusal",
            refused,
            flagged.clone(),
            AiState::Refused { explanation: "This request was flagged.".into(), text: flagged.explain() },
        ),
        (
            "plan used up",
            quota,
            StopCause::QuotaUsedUp { resets_at: at.clone() },
            AiState::QuotaUsedUp { resets_at: at },
        ),
        (
            "no credit",
            ending(&error(Some(400), "", "Credit balance is too low")),
            StopCause::QuotaUsedUp { resets_at: None },
            AiState::QuotaUsedUp { resets_at: None },
        ),
        (
            "signed out",
            ending(&error(None, "no_credential", "Not logged in")),
            StopCause::NotSignedIn { detail: "Not logged in".into() },
            AiState::NotSignedIn,
        ),
        (
            "offline",
            ending(&error(None, "connection_failed", "API Error: Connection refused")),
            StopCause::Offline { host: "api.anthropic.com".into() },
            AiState::Offline,
        ),
        ("overloaded", ending(&error(Some(529), "", "Overloaded")), busy.clone(), AiState::Unavailable),
        ("no such model", ending(&error(Some(404), "", "model")), unknown.clone(), not_ready(&unknown)),
        (
            "budget",
            ending(
                &json!({ "subtype": "error_max_budget_usd", "is_error": true, "terminal_reason": "budget_exhausted" }),
            ),
            StopCause::Limit(Limit::Cost),
            AiState::LimitReached { what: "cost".into() },
        ),
    ];
    for (name, turns, cause, state) in cases {
        let play = Play::turns(&turns);
        assert_eq!(play.run(), cause, "{name}");
        assert_eq!(play.stage.states(), [AiState::Running, state], "{name}");
    }
}

#[test]
fn another_model_ends_the_run() {
    for script in [
        json!({ "model": "claude-opus-5", "turns": [[{ "text": "Hello." }, { "call": "links_set", "input": { "id": "l1" } }]] }),
        json!({ "turns": [[{ "line": { "type": "system", "subtype": "model_refusal_fallback",
                                       "original_model": MODEL, "fallback_model": "claude-opus-5" } }, { "hang": true }]] }),
    ] {
        let play = Play::new(&script);
        let (asked, got) = (MODEL.to_owned(), "claude-opus-5".to_owned());
        assert_eq!(play.run(), StopCause::OtherModel { asked: asked.clone(), got: got.clone() });
        assert_eq!(play.stage.states().last(), Some(&AiState::OtherModel { asked, got }));
        assert!(play.stage.bench.names().is_empty());
    }
}

/// A call comes through the bridge, the answer it belongs to through the output of the program. Whichever is faster, the
/// answer goes first: it says which model speaks and what it has read.
#[test]
fn a_call_that_overtakes_its_answer_waits_for_it() {
    let early = json!({ "call": "links_set", "input": { "id": "l1" }, "early": 300 });
    let play = Play::new(&json!({ "model": "claude-opus-5", "turns": [[early]] }));
    assert!(matches!(play.run(), StopCause::OtherModel { .. }));
    assert!(play.stage.bench.names().is_empty(), "nothing is done for a model nobody chose");

    let play = Play::turns(&json!([[early]]));
    let (bench, order) = (play.stage.bench.clone(), play.stage.order.clone());
    let mut host = play.stage.host();
    host.news = Arc::new(move || {
        let news = (!bench.names().is_empty()).then(|| "C-9 is now CH.".to_owned());
        order.lock().unwrap().extend(news.is_some().then_some("news"));
        news
    });
    let run = play.stage.engine.start(play.provider.clone(), plan(MODEL), host, "Solve this.");
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert_eq!(*play.stage.order.lock().unwrap(), ["turn", "news"], "what it was told is not taken for read");
}

#[test]
fn nothing_is_sent_unless_exactly_our_tools_are_there() {
    for script in [json!({ "server_status": "failed" }), json!({ "extra_tool": "Bash" })] {
        let play = Play::new(&script);
        assert!(matches!(play.run(), StopCause::NotIsolated { .. }), "{script}");
        assert!(play.told().is_empty(), "{script}: {:?}", play.told());
    }
    // If it only shows in the report of the turn, the run ends there.
    let play = Play::new(&json!({ "late_tool": "Bash", "turns": [[{ "hang": true }]] }));
    assert_eq!(play.run(), StopCause::NotIsolated { what: "the tool Bash is not ours".into() });
}

#[test]
fn a_missing_old_or_signed_out_program_is_said_before_the_start() {
    let play = Play::new(&json!({ "version": "2.1.100" }));
    assert_eq!(play.run(), StopCause::TooOld { found: "2.1.100".into(), needed: "2.1.285".into() });
    let play = Play::new(&json!({ "account": { "loggedIn": false, "authMethod": "none" } }));
    assert!(matches!(play.stage.engine.check(play.provider.as_ref()), Err(StopCause::NotSignedIn { .. })));
    assert_eq!(play.run().state(), AiState::NotSignedIn);
    assert!(play.log().is_empty(), "no run was started");
}

#[test]
fn a_program_that_dies_is_an_ending_with_its_last_words() {
    let play = Play::new(&json!({ "dies_at_start": "Error: something is wrong here" }));
    assert_eq!(play.run(), StopCause::Unexpected("Claude Code ended: Error: something is wrong here".into()));
    let play = Play::turns(&json!([[{ "text": "Let me" }, { "exit": 9 }]]));
    assert_eq!(play.run(), StopCause::Unexpected("Claude Code ended: something broke inside".into()));
    assert_eq!(play.stage.states().len(), 2);
}

#[test]
fn a_message_in_the_middle_joins_the_turn_or_begins_another() {
    let play = Play::turns(&json!([
        [{ "call": "engine_run", "input": { "ms": 400 } }, { "text": "Seen." }],
        [{ "text": "And this." }]
    ]));
    let run = play.stage.start(play.provider.clone(), plan(MODEL));
    play.stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.say("Mind the ring strain.");
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert_eq!(play.told().len(), 2);
    assert_eq!(play.stage.shown(), "Seen.", "one turn dealt with both messages");
}

#[test]
fn pausing_and_stopping_work_across_the_programs() {
    let play = Play::turns(&json!([[
        { "call": "engine_run", "input": { "ms": 200 } },
        { "call": "links_set", "input": { "id": "l1" } },
        { "call": "engine_run", "input": { "ms": 60000 } }
    ]]));
    let run = play.stage.start(play.provider.clone(), plan(MODEL));
    play.stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.pause();
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(play.stage.bench.names(), ["engine.run"]);
    run.go_on();
    // Not only called, but at work: the third step of the script.
    play.stage.wait_until("the second engine", |e| {
        e.iter().any(|e| matches!(e, RunEvent::CallProgress { call, .. } if call == "toolu_2"))
    });
    run.stop();
    assert_eq!(run.wait(Duration::from_secs(15)), Some(StopCause::Stopped));
    assert_eq!(play.stage.states().last(), Some(&AiState::Stopped));
    assert!(play.stage.transcript().contains("\"text\":\"Stopped.\""), "the engine was told");
    let last = play.stage.lines.lock().unwrap().last().cloned().unwrap();
    assert!(last.contains("\"line\":\"state\""), "nothing comes after the end: {last}");
}

#[test]
fn a_run_continues_its_conversation_or_tells_it_again() {
    let first = Play::turns(&json!([[{ "call": "links_set", "input": { "id": "l7" } }, { "text": "Held back." }]]));
    assert_eq!(first.run(), StopCause::Finished);
    let lines = first.stage.lines.lock().unwrap().clone();
    let past = Past::read(lines.iter().map(String::as_str));
    let id = past.session.clone().unwrap();

    let second = Play::new(&json!({}));
    let run = second.stage.engine.resume(second.provider.clone(), plan(MODEL), second.stage.host(), past.clone(), None);
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    assert!(second.log()[0]["arguments"].to_string().contains(&format!("\"--resume\",\"{id}\"")));
    assert_eq!(second.told().len(), 1);
    assert_eq!(run.usage().requests, 3, "use is added up");

    // Claude Code has deleted the conversation meanwhile.
    let third = Play::new(&json!({ "forgotten": id }));
    let run =
        third.stage.engine.resume(third.provider.clone(), plan(MODEL), third.stage.host(), past, Some("Go on.".into()));
    assert_eq!(run.wait(LONG), Some(StopCause::Finished));
    let told = &third.told()[0];
    for part in ["continues in a new conversation", "You called links_set {\"id\":\"l7\"}", "You: Held back.", "Go on."]
    {
        assert!(told.contains(part), "{part} is missing in: {told}");
    }
    let session = Past::read(third.stage.lines.lock().unwrap().iter().map(String::as_str)).session;
    assert!(session.is_some_and(|s| s != id));
}

fn is_alive(process: u64) -> bool {
    let (program, arguments) = if cfg!(windows) {
        ("tasklist", vec!["/NH".to_owned(), "/FI".to_owned(), format!("PID eq {process}")])
    } else {
        ("ps", vec!["-o".to_owned(), "pid=,stat=".to_owned(), "-p".to_owned(), process.to_string()])
    };
    let output = std::process::Command::new(program).args(arguments).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    // A process that is dead but not yet collected by its parent is dead enough.
    text.contains(&process.to_string()) && !text.contains('Z')
}

#[test]
fn a_program_that_does_not_listen_is_ended_with_everything_it_started() {
    let play = Play::turns(&json!([[{ "text": "Let me think." }, { "deaf": true }]]));
    let run = play.stage.start(play.provider.clone(), plan(MODEL));
    play.stage.wait_until("text", |e| e.iter().any(|e| matches!(e, RunEvent::Text { .. })));
    let log = play.log();
    let processes: Vec<u64> = log
        .iter()
        .find_map(|l| l["processes"].as_array())
        .map(|p| p.iter().filter_map(Value::as_u64).collect())
        .unwrap();
    assert!(processes.iter().all(|p| is_alive(*p)), "the test can see them: {processes:?}");
    run.stop();
    assert_eq!(run.wait(LONG), Some(StopCause::Stopped));
    std::thread::sleep(Duration::from_millis(500));
    let left: Vec<&u64> = processes.iter().filter(|p| is_alive(**p)).collect();
    assert!(left.is_empty(), "still there: {left:?} of {processes:?}");
}
