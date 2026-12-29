//! Both network providers against the scripted service: every ending, every kind of stream.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::provider::anthropic::{Anthropic, Flavour, Settings};
use desk_ai::provider::openai::{Abilities, OpenAi, Profile};
use desk_ai::{Limit, Past, Provider, RunEvent, Secret, StopCause};
use desk_ai_check::service::{Options, Reply, Service};
use desk_ai_check::stage::{MARKER, Stage, claude_api, openai_like, patience, plan};
use desk_core::model::AiState;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MODEL: &str = "claude-opus-5-6";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Dialect {
    Claude,
    OpenAi,
}
const BOTH: [Dialect; 2] = [Dialect::Claude, Dialect::OpenAi];

fn provider(dialect: Dialect, address: &str) -> Arc<dyn Provider> {
    match dialect {
        Dialect::Claude => claude_api(address),
        Dialect::OpenAi => Arc::new(OpenAi::new(openai_like(address, Profile::Other))),
    }
}

fn error(status: u16, body: Value) -> Reply {
    Reply::Error { status, headers: vec![], body }
}

fn play(dialect: Dialect, options: Options, script: Vec<Reply>) -> (StopCause, Stage, Service) {
    let service = Service::start(options, script);
    let stage = Stage::default();
    let cause = stage.play(provider(dialect, &service.address), plan(MODEL));
    (cause, stage, service)
}

fn a_whole_run() -> Vec<Reply> {
    vec![
        Reply::Calls(vec![("project_state", "{}".into())]),
        Reply::Calls(vec![("links_set", r#"{"id":"l3 ä€"}"#.into()), ("view_picture", String::new())]),
        Reply::Text("It is camphor ä€😀."),
    ]
}

#[test]
fn a_run_with_tools_ends_well_however_the_stream_is_cut() {
    for dialect in BOTH {
        for (chop, odd) in [(None, false), (Some(1), true), (Some(7), true), (None, true)] {
            let (cause, stage, service) = play(dialect, Options { chop, odd, ..Options::default() }, a_whole_run());
            let what = format!("{dialect:?} {chop:?} {odd}");
            assert_eq!(cause, StopCause::Finished, "{what}");
            service.audit().unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(stage.bench.names(), ["project.state", "links.set", "view.picture"], "{what}");
            assert_eq!(stage.bench.calls.lock().unwrap()[1].1["id"], "l3 ä€", "{what}");
            assert_eq!(stage.shown(), "It is camphor ä€😀.", "{what}");
            let ends: Vec<AiState> = stage.states();
            assert_eq!(ends, [AiState::Running, AiState::Finished], "exactly one end, {what}");
        }
    }
}

#[test]
fn unknown_blocks_and_thinking_go_back_unchanged() {
    let (_, _, service) = play(Dialect::Claude, Options { odd: true, ..Options::default() }, a_whole_run());
    let second = &service.asked()[1].body["messages"][1]["content"];
    assert_eq!(second[0], json!({ "type": "thinking", "thinking": "Hm, 199 ppm …", "signature": "c2ln" }));
    assert_eq!(second[1], json!({ "type": "invented_later", "x": [1.5, null], "a": "ä" }));
    assert_eq!(second[2]["type"], "tool_use");
}

#[test]
fn pictures_go_where_each_interface_allows_them() {
    let (_, _, service) = play(Dialect::Claude, Options::default(), a_whole_run());
    let last = service.asked().pop().unwrap();
    let results = last.body["messages"].as_array().unwrap().last().unwrap()["content"].clone();
    assert_eq!(results.as_array().unwrap().len(), 2, "both results in one message");
    assert_eq!(results[1]["content"][1]["source"]["media_type"], "image/png");
    assert_eq!((last.key_in, last.version.as_deref()), (Some("x-api-key"), Some("2026-10-21")));

    let (_, _, service) = play(Dialect::OpenAi, Options::default(), a_whole_run());
    let last = service.asked().pop().unwrap();
    let roles: Vec<&str> =
        last.body["messages"].as_array().unwrap().iter().filter_map(|m| m["role"].as_str()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "tool", "assistant", "tool", "tool", "user"]);
    let picture = &last.body["messages"][7]["content"];
    assert!(picture[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(last.key_in, Some("authorization"));
}

#[test]
fn every_failure_has_its_own_ending() {
    let quota = StopCause::QuotaUsedUp { resets_at: None };
    let refused = |category: &str| StopCause::Refused {
        category: Some(category.into()),
        explanation: Some("This request was flagged.".into()),
    };
    let say = |kind: &str, text: &str| json!({ "type": "error", "error": { "type": kind, "message": text } });
    type Case = (&'static str, Vec<Reply>, StopCause, AiState);
    let cases = |dialect: Dialect| -> Vec<Case> {
        let failed = |cause: &StopCause| AiState::Failed { text: cause.explain() };
        let not_ready = |cause: &StopCause| AiState::NotReady { text: cause.explain() };
        let flagged = refused(if dialect == Dialect::Claude { "bio" } else { "content_filter" });
        let refusal = refused("bio");
        let flagged_state =
            AiState::Refused { explanation: "This request was flagged.".into(), text: refusal.explain() };
        let used_up = AiState::QuotaUsedUp { resets_at: None };
        let forbidden = StopCause::NotPermitted { detail: "no".into() };
        let unknown = StopCause::NoSuchModel { model: MODEL.into() };
        let busy = StopCause::Unavailable { status: Some(529) };
        let again = |r: Reply| vec![r.clone(), r.clone(), r];
        let mut all = vec![
            ("refusal at once", vec![Reply::Refusal { said_before: "" }], flagged.clone(), flagged_state.clone()),
            ("refusal in the middle", vec![Reply::Refusal { said_before: "The first " }], flagged, flagged_state),
            ("too long", vec![Reply::TooLong], StopCause::TooLong, failed(&StopCause::TooLong)),
            (
                "bad key",
                vec![error(401, say("authentication_error", "invalid key"))],
                StopCause::NotSignedIn { detail: "invalid key".into() },
                AiState::NotSignedIn,
            ),
            ("no money", vec![error(402, say("billing_error", "pay"))], quota.clone(), used_up.clone()),
            ("forbidden", vec![error(403, say("permission_error", "no"))], forbidden.clone(), not_ready(&forbidden)),
            ("no such model", vec![error(404, say("not_found_error", "model"))], unknown.clone(), not_ready(&unknown)),
            (
                "too large",
                vec![error(413, say("request_too_large", "x"))],
                StopCause::TooLong,
                failed(&StopCause::TooLong),
            ),
            ("overloaded", again(error(529, say("overloaded_error", "x"))), busy.clone(), AiState::Unavailable),
        ];
        let empty = if dialect == Dialect::Claude {
            vec![
                error(400, say("invalid_request_error", "Your credit balance is too low to access the Anthropic API.")),
                error(
                    429,
                    json!({ "type": "error", "error": { "type": "rate_limit_error", "message": "limit",
                                   "details": { "error_code": "enforced_spend_limit_reached" } } }),
                ),
            ]
        } else {
            vec![error(
                429,
                json!({ "error": { "type": "insufficient_quota", "code": "credit_balance_exhausted", "message": "x" } }),
            )]
        };
        all.extend(empty.into_iter().map(|r| ("account empty", vec![r], quota.clone(), used_up.clone())));
        all
    };
    for dialect in BOTH {
        for (name, script, cause, state) in cases(dialect) {
            let requests = script.len();
            let (got, stage, service) = play(dialect, Options::default(), script);
            assert_eq!(got, cause, "{dialect:?} {name}");
            assert_eq!(stage.states(), [AiState::Running, state], "{dialect:?} {name}");
            assert_eq!(service.asked().len(), requests, "{dialect:?} {name}: tried again without need, or not enough");
            assert!(stage.bench.names().is_empty(), "{dialect:?} {name}: a tool was used");
            assert!(!got.explain().de.is_empty());
        }
    }
}

#[test]
fn passing_trouble_is_overcome_and_half_answers_do_not_count() {
    let wait = |after: &str| Reply::Error {
        status: 429,
        headers: vec![("retry-after", after.into())],
        body: json!({ "error": { "type": "rate_limit_error", "message": "slow down" } }),
    };
    for dialect in BOTH {
        for (name, trouble) in [
            ("429", wait("0")),
            ("500", error(500, json!({ "error": { "type": "api_error", "message": "x" } }))),
            ("error in the stream", Reply::ErrorInStream { kind: "overloaded_error" }),
            ("breaks off", Reply::BreaksOff),
            ("silence", Reply::Silence(Duration::from_secs(4))),
        ] {
            let script = vec![Reply::Calls(vec![("project_state", "{}".into())]), trouble, Reply::Text("Whole.")];
            let (cause, stage, service) = play(dialect, Options::default(), script);
            assert_eq!(cause, StopCause::Finished, "{dialect:?} {name}");
            assert_eq!(stage.shown(), "Whole.", "{dialect:?} {name}");
            assert!(!stage.transcript().contains("Half a"), "{dialect:?} {name}");
            assert_eq!(stage.bench.names(), ["project.state"], "{dialect:?} {name}");
            let retried =
                stage.events.lock().unwrap().iter().filter(|e| matches!(e, RunEvent::Retrying { .. })).count();
            assert_eq!(retried, 1, "{dialect:?} {name}");
            let asked = service.asked();
            assert_eq!(asked[1].body["messages"], asked[2].body["messages"], "{dialect:?} {name}: same request again");
        }
        // A wait longer than anyone wants to sit there is an ending.
        let (cause, ..) = play(dialect, Options::default(), vec![wait("3600")]);
        assert_eq!(cause, StopCause::Unavailable { status: Some(429) }, "{dialect:?}");
    }
}

#[test]
fn without_a_network_the_run_is_offline_and_can_go_on() {
    for dialect in BOTH {
        let stage = Stage::default();
        // A port nobody listens on.
        let cause = stage.play(provider(dialect, "http://127.0.0.1:9"), plan(MODEL));
        assert_eq!(cause, StopCause::Offline { host: "127.0.0.1".into() });
        assert!(cause.can_resume());
        assert_eq!(stage.states().last(), Some(&AiState::Offline));
    }
}

#[test]
fn another_model_ends_the_run_before_anything_is_done() {
    for dialect in BOTH {
        let options = Options { model: Some("claude-opus-5"), ..Options::default() };
        let (cause, stage, _) = play(dialect, options, a_whole_run());
        let (asked, got) = (MODEL.to_owned(), "claude-opus-5".to_owned());
        assert_eq!(cause, StopCause::OtherModel { asked: asked.clone(), got: got.clone() });
        assert_eq!(stage.states().last(), Some(&AiState::OtherModel { asked, got }));
        assert!(stage.bench.names().is_empty());
    }
}

#[test]
fn an_unknown_ending_is_not_taken_for_success() {
    let (cause, ..) = play(Dialect::Claude, Options::default(), vec![Reply::OddStop]);
    assert!(matches!(cause, StopCause::Unexpected(what) if what.contains("invented_later")));
}

#[test]
fn stopping_closes_the_connection_at_once() {
    for dialect in BOTH {
        let service =
            Service::start(Options::default(), [Reply::Slow { pieces: 200, pause: Duration::from_millis(50) }]);
        let stage = Stage::default();
        let run = stage.start(provider(dialect, &service.address), plan(MODEL));
        stage.wait_until("text", |e| e.iter().any(|e| matches!(e, RunEvent::Text { .. })));
        let begun = Instant::now();
        run.stop();
        assert_eq!(run.wait(Duration::from_secs(5)), Some(StopCause::Stopped));
        assert!(begun.elapsed() < Duration::from_secs(1), "{:?}", begun.elapsed());
        assert_eq!(stage.states(), [AiState::Running, AiState::Stopped]);
    }
}

#[test]
fn broken_input_goes_back_to_the_model_and_ends_the_run_if_it_stays_broken() {
    let broken = || Reply::Calls(vec![("links_set", r#"{"id": "#.into())]);
    let (cause, stage, service) = play(
        Dialect::OpenAi,
        Options::default(),
        vec![broken(), Reply::Calls(vec![("links_set", r#"{"id":"l1"}"#.into())])],
    );
    assert_eq!(cause, StopCause::Finished);
    assert_eq!(stage.bench.names(), ["links.set"], "only the valid call is carried out");
    let after = &service.asked()[1].body["messages"];
    assert_eq!(after[2]["tool_calls"][0]["function"]["arguments"], "{}", "servers stumble over broken JSON");
    assert!(after[3]["content"].as_str().unwrap().contains("not valid JSON"));

    let (cause, ..) = play(Dialect::OpenAi, Options::default(), vec![broken(), broken(), broken()]);
    assert_eq!(cause, StopCause::ToolsMisused);
    let (cause, stage, _) = play(Dialect::Claude, Options::default(), vec![broken()]);
    assert_eq!((cause, stage.bench.names().len()), (StopCause::Finished, 0));
}

#[test]
fn a_call_written_as_text_is_not_carried_out() {
    let as_text = Reply::Text("<tool_call>{\"name\": \"links_set\", \"arguments\": {\"id\": \"l1\"}}</tool_call>");
    let (cause, stage, service) =
        play(Dialect::OpenAi, Options::default(), vec![as_text.clone(), Reply::Text("Sorry.")]);
    assert_eq!(cause, StopCause::Finished);
    assert!(stage.bench.names().is_empty());
    assert!(service.asked()[1].raw.contains("written as text"));
    let (cause, ..) = play(Dialect::OpenAi, Options::default(), vec![as_text.clone(), as_text.clone(), as_text]);
    assert_eq!(cause, StopCause::ToolsMisused);
}

#[test]
fn a_mistake_in_a_tool_does_not_end_the_run() {
    let script = vec![Reply::Calls(vec![("app_mistake", "{}".into()), ("no_such_tool", "{}".into())])];
    let (cause, _, service) = play(Dialect::Claude, Options::default(), script);
    assert_eq!(cause, StopCause::Finished);
    let results = &service.asked()[1].body["messages"][2]["content"];
    assert_eq!((&results[0]["is_error"], &results[1]["is_error"]), (&json!(true), &json!(true)));
    assert!(results[1]["content"][0]["text"].as_str().unwrap().contains("links_set"), "names what there is");
}

#[test]
fn a_server_that_drops_the_instructions_is_noticed() {
    let service = Service::start(Options { context: Some(300), ..Options::default() }, a_whole_run());
    let settings = Settings {
        name: "Ollama".into(),
        base: service.address.clone(),
        flavour: Flavour::Compatible,
        key: None,
        patience: patience(),
    };
    for provider in [
        Arc::new(Anthropic::new(settings)) as Arc<dyn Provider>,
        Arc::new(OpenAi::new(openai_like(&service.address, Profile::Ollama))),
    ] {
        let stage = Stage::default();
        let cause = stage.play(provider, plan("local-model"));
        assert!(matches!(cause, StopCause::ContextTooSmall { seen: 300..=310 }), "{cause:?}");
        assert!(stage.bench.names().is_empty());
    }
}

#[test]
fn limits_hold_before_each_request_and_each_tool() {
    for dialect in BOTH {
        let service = Service::start(Options::default(), a_whole_run());
        let stage = Stage::default();
        let mut tight = plan(MODEL);
        tight.limit_tokens = Some(10);
        let cause = stage.play(provider(dialect, &service.address), tight);
        assert_eq!(cause, StopCause::Limit(Limit::Tokens), "{dialect:?}");
        assert_eq!(stage.states().last(), Some(&AiState::LimitReached { what: "tokens".into() }));
        assert_eq!((service.asked().len(), stage.bench.names().len()), (1, 0), "{dialect:?}");

        // Too little even for the first request: nothing is sent.
        let mut poor = plan(MODEL);
        poor.limit_usd = Some(0.000_01);
        let stage = Stage::default();
        let cause = stage.play(provider(dialect, &service.address), poor);
        assert_eq!(cause, StopCause::Limit(Limit::Cost), "{dialect:?}");
        assert_eq!(service.asked().len(), 1, "{dialect:?}");
    }
}

#[test]
fn an_answer_cannot_cost_more_than_what_is_left() {
    let service = Service::start(Options::default(), []);
    let stage = Stage::default();
    let mut small = plan(MODEL);
    small.limit_usd = Some(0.20);
    assert_eq!(stage.play(provider(Dialect::Claude, &service.address), small), StopCause::Finished);
    let most = service.asked()[0].body["max_tokens"].as_u64().unwrap();
    // 0.20 USD at 20 USD per million is 10,000 tokens, less what the request itself costs.
    assert!((8_000..10_000).contains(&most), "{most}");
}

#[test]
fn a_cost_limit_without_a_price_is_refused() {
    let service = Service::start(Options::default(), []);
    let stage = Stage::default();
    let mut p = plan("claude-of-tomorrow");
    p.limit_usd = Some(1.0);
    let cause = stage.play(provider(Dialect::Claude, &service.address), p);
    assert_eq!(cause, StopCause::PriceUnknown { model: "claude-of-tomorrow".into() });
    assert!(service.asked().is_empty());
}

#[test]
fn a_run_goes_on_after_a_crash_with_the_same_bytes() {
    for dialect in BOTH {
        let service = Service::start(Options { odd: true, ..Options::default() }, a_whole_run());
        let first = Stage::default();
        assert_eq!(first.play(provider(dialect, &service.address), plan(MODEL)), StopCause::Finished);
        let lines = first.lines.lock().unwrap().clone();
        let costs = first.events.lock().unwrap().iter().rev().find_map(|e| match e {
            RunEvent::Usage { usage, .. } => usage.cost_usd,
            _ => None,
        });

        // The app dies after the second answer, before its two results were written.
        let cut = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains("\"line\":\"message\"") && l.contains("assistant"))
            .nth(1)
            .map(|(i, _)| i + 1)
            .unwrap();
        let mut left: Vec<&str> = lines[..cut].iter().map(String::as_str).collect();
        left.push("{\"at\":\"2026-01-01T0");
        let again = Stage::default();
        let run = again.engine.resume(
            provider(dialect, &service.address),
            plan(MODEL),
            again.host(),
            Past::read(left),
            Some("Go on, please.".into()),
        );
        assert_eq!(run.wait(Duration::from_secs(20)), Some(StopCause::Finished), "{dialect:?}");
        let asked = service.asked();
        let (before, after) = (&asked[1].raw, &asked.last().unwrap().raw);
        let messages = |raw: &str| raw.split_once("\"messages\":[").unwrap().1.trim_end_matches("]}").to_owned();
        assert!(messages(after).starts_with(&messages(before)), "{dialect:?}");
        assert!(after.contains("before the result was recorded") && after.contains("Go on, please."), "{dialect:?}");
        assert!(run.usage().cost_usd < costs.map(|c| c * 2.0) && run.usage().requests == 3, "{:?}", run.usage());
    }
}

#[test]
fn the_key_turns_up_nowhere() {
    for dialect in BOTH {
        let script = vec![
            Reply::Calls(vec![("project_state", "{}".into())]),
            error(401, json!({ "error": { "type": "authentication_error", "message": "" } })),
        ];
        let options = Options { quote_key: true, ..Options::default() };
        let service = Service::start(options, script);
        let stage = Stage::default();
        let provider = provider(dialect, &service.address);
        let cause = stage.play(provider, plan(MODEL));
        assert!(matches!(&cause, StopCause::NotSignedIn { detail } if detail.contains("[key]")), "{cause:?}");
        let everything =
            format!("{cause:?} {} {:?} {:?}", stage.transcript(), stage.events.lock().unwrap(), cause.explain());
        assert!(!everything.contains(MARKER) && !everything.contains("8c1f2a77"), "{dialect:?}");
        assert!(everything.contains("[key]"), "the test itself works: the service did quote the key");
    }
    assert!(!format!("{:?}", openai_like("http://localhost", Profile::OpenAi)).contains("MARKER"));
}

#[test]
fn checking_a_connection_sends_nothing_of_the_project() {
    let service = Service::start(Options::default(), []);
    let stage = Stage::default();
    for dialect in BOTH {
        let ready = stage.engine.check(provider(dialect, &service.address).as_ref()).unwrap();
        assert!(ready.models.contains(&"local-model".to_owned()) && ready.billed);
    }
    assert!(service.seen().iter().all(|s| s.raw.is_empty()));
    let no_key = Anthropic::new(Settings::claude(Secret::new("")));
    assert!(matches!(stage.engine.check(&no_key), Err(StopCause::NotSignedIn { .. })));
}

#[test]
fn the_probe_tells_what_a_model_can_do() {
    for (blind, clumsy) in [(false, false), (true, false), (false, true)] {
        let service = Service::start(Options { blind, clumsy, ..Options::default() }, []);
        let stage = Stage::default();
        let openai = OpenAi::new(openai_like(&service.address, Profile::Vllm));
        let found = stage.engine.wait_for(openai.probe("local-model")).unwrap();
        assert_eq!(found, Abilities { tools: !clumsy, images: !blind });
        assert_eq!(service.asked().len(), 2);
    }
}

#[test]
fn openrouter_may_not_change_the_maker_silently() {
    let service = Service::start(Options { odd: true, ..Options::default() }, a_whole_run());
    let stage = Stage::default();
    let cause = stage.play(Arc::new(OpenAi::new(openai_like(&service.address, Profile::OpenRouter))), plan(MODEL));
    assert_eq!(cause, StopCause::Finished);
    let provider = &service.asked()[0].body["provider"];
    assert_eq!(provider, &json!({ "require_parameters": true, "allow_fallbacks": false }));
}

#[test]
fn a_run_goes_on_with_another_model_or_service_from_its_record() {
    for (from, to) in [(BOTH[0], BOTH[0]), (BOTH[0], BOTH[1]), (BOTH[1], BOTH[0])] {
        let service = Service::start(Options::default(), a_whole_run());
        let first = Stage::default();
        assert_eq!(first.play(provider(from, &service.address), plan(MODEL)), StopCause::Finished);
        let lines = first.lines.lock().unwrap().clone();
        let past = Past::read(lines.iter().map(String::as_str));
        assert_eq!(past.system.as_deref(), Some(plan(MODEL).system.as_str()));
        let other = Service::start(Options::default(), []);
        let again = Stage::default();
        let mut next = plan("claude-sonnet-5-6");
        next.limit_usd = None;
        let run = again.engine.resume(provider(to, &other.address), next, again.host(), past, Some("Go on.".into()));
        assert_eq!(run.wait(Duration::from_secs(20)), Some(StopCause::Finished), "{from:?} {to:?}");
        other.audit().unwrap();
        let raw = &other.asked()[0].raw;
        // Told in words; messages made for another beginning would be refused or lose their thinking.
        assert!(raw.contains("continues in a new conversation") && raw.contains("You called"), "{raw}");
        assert!(!raw.contains("tool_use_id") && !raw.contains("tool_call_id"), "{raw}");
        // The next time, the messages of the second part are used and not those of the first.
        let mut all = lines.clone();
        all.extend(again.lines.lock().unwrap().iter().cloned());
        let past = Past::read(all.iter().map(String::as_str));
        let third = Service::start(Options::default(), []);
        let last = Stage::default();
        let mut next = plan("claude-sonnet-5-6");
        next.limit_usd = None;
        let run = last.engine.resume(provider(to, &third.address), next, last.host(), past, Some("Once more.".into()));
        assert_eq!(run.wait(Duration::from_secs(20)), Some(StopCause::Finished));
        third.audit().unwrap();
        let raw = &third.asked()[0].raw;
        assert!(raw.contains("Go on.") && raw.contains("Once more."));
        assert_eq!(raw.matches("continues in a new conversation").count(), 1, "{raw}");
    }
}

/// Services such as Ollama listen on 127.0.0.1 only and are entered as `localhost`, which Windows takes for ::1 first. The best of
/// several counts, because a busy computer can be slow for other reasons; waiting for the wrong address took 0.3 s every time.
#[test]
fn a_service_on_this_computer_is_reached_at_once_by_its_name() {
    let service = Service::start(Options::default(), []);
    let address = service.address.replace("127.0.0.1", "localhost");
    assert_ne!(address, service.address);
    let stage = Stage::default();
    let first_request = |n: usize| {
        let begun = Instant::now();
        let run = stage.start(claude_api(&address), plan(MODEL));
        while service.asked().len() < n {
            assert!(begun.elapsed() < Duration::from_secs(30), "no request");
            std::thread::sleep(Duration::from_millis(1));
        }
        let took = begun.elapsed();
        assert_eq!(run.wait(Duration::from_secs(30)), Some(StopCause::Finished));
        took
    };
    let best = (1..=5).map(first_request).min().unwrap();
    assert!(best < Duration::from_millis(150), "{best:?} until the first request");
}
