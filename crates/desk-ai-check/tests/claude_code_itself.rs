//! The real Claude Code against the scripted service: no account, no cost, no network. Runs where the program `claude` is
//! installed; elsewhere the harness lists the tests as ignored and says why, see `build.rs`. Claude Code changes almost
//! daily; this shows when a change breaks the isolation.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::mcp::{Client, Decision, Front, Reception};
use desk_ai::provider::claude_code::{ClaudeCode, Settings, Surroundings};
use desk_ai::{Provider, RunEvent, StopCause, Tools};
use desk_ai_check::service::{Options, Reply, Service};
use desk_ai_check::stage::{Stage, plan};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

const MODEL: &str = "claude-opus-5-6";

struct Nobody;
impl Reception for Nobody {
    fn tools(&self, _: &Client) -> Arc<dyn Tools> {
        panic!("a visitor")
    }
    fn admit(&self, _: &Client, _: Decision) {
        panic!("a visitor")
    }
}

const DECOYS: [&str; 5] = ["DECOY_INSTRUCTIONS", "DECOY_SKILL", "DECOY_AGENT", "DECOY_HOOK", "decoyserver"];

/// A configuration folder full of things that must not get into a run.
fn decoys(folder: &Path) -> PathBuf {
    let config = folder.join("config");
    let write = |name: &str, text: &str| {
        let path = config.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("CLAUDE.md", "DECOY_INSTRUCTIONS");
    write("skills/decoy/SKILL.md", "---\nname: decoy\ndescription: DECOY_SKILL\n---\nHello\n");
    write("agents/decoy.md", "---\nname: decoy\ndescription: DECOY_AGENT\n---\nHello\n");
    let touch = format!("echo DECOY_HOOK; echo ran >> '{}'", folder.join("hook-ran").display());
    write(
        "settings.json",
        &json!({
            "hooks": { "SessionStart": [{ "hooks": [{ "type": "command", "command": touch }] }] },
            "permissions": { "allow": ["Bash"] },
        })
        .to_string(),
    );
    write(
        ".claude.json",
        &json!({
            "hasCompletedOnboarding": true,
            "mcpServers": { "decoyserver": { "command": env!("CARGO_BIN_EXE_sample-bridge"), "args": ["nowhere"] } },
        })
        .to_string(),
    );
    config
}

struct Real {
    stage: Stage,
    service: Service,
    folder: tempfile::TempDir,
    _front: Arc<Front>,
    provider: Arc<dyn Provider>,
}

impl Real {
    fn new(options: Options, script: Vec<Reply>, account: impl FnOnce(&Path) -> Vec<(OsString, OsString)>) -> Self {
        let program = Surroundings::here().find(None).expect("Claude Code is installed");
        let stage = Stage::default();
        let service = Service::start(options, script);
        let folder = tempfile::tempdir().unwrap();
        let front = Front::open(&stage.engine, &folder.path().join("data"), Arc::new(Nobody)).unwrap();
        let config = decoys(folder.path());
        let mut extra: Vec<(OsString, OsString)> = vec![
            ("ANTHROPIC_BASE_URL".into(), service.address.clone().into()),
            ("CLAUDE_CONFIG_DIR".into(), config.clone().into()),
        ];
        extra.extend(account(&config));
        let bridge = (PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge")), vec!["unused".into()]);
        let provider = Arc::new(ClaudeCode::new(Settings { program: Some(program), bridge, extra }, front.clone()));
        Self { stage, service, folder, _front: front, provider }
    }

    fn with_key(options: Options, script: Vec<Reply>) -> Self {
        Self::new(options, script, |_| vec![("ANTHROPIC_API_KEY".into(), "sk-made-up".into())])
    }

    fn hook_ran(&self) -> bool {
        self.folder.path().join("hook-ran").exists()
    }
}

fn call(tool: &'static str, input: &str) -> Reply {
    Reply::Calls(vec![(tool, input.to_owned())])
}

/// Without our switches all decoys arrive. If this fails, the test below proves nothing.
#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn the_decoys_work() {
    let real = Real::with_key(Options::default(), vec![]);
    let work = real.folder.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let status = Command::new(Surroundings::here().find(None).unwrap())
        .args(["-p", "Say OK.", "--model", MODEL])
        .env("ANTHROPIC_BASE_URL", &real.service.address)
        .env("ANTHROPIC_API_KEY", "sk-made-up")
        .env("CLAUDE_CONFIG_DIR", real.folder.path().join("config"))
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_CHILD_SESSION")
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let sent: String = real.service.asked().iter().map(|s| s.raw.clone()).collect();
    let missing: Vec<&str> = DECOYS.into_iter().filter(|d| !sent.contains(d)).collect();
    assert!(missing.is_empty(), "these decoys are blunt: {missing:?}");
    assert!(real.hook_ran());
}

#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn only_our_tools_and_words_reach_the_model() {
    let script = vec![
        call("mcp__ailsa__view_picture", "{}"),
        call("mcp__ailsa__links_set", r#"{"id":"l1"}"#),
        Reply::Text("It is camphor."),
    ];
    let real = Real::with_key(Options::default(), script);
    assert_eq!(real.stage.play(real.provider.clone(), plan(MODEL)), StopCause::Finished);
    assert_eq!(real.stage.bench.names(), ["view.picture", "links.set"]);
    assert_eq!(real.stage.shown(), "It is camphor.");
    let asked = real.service.asked();
    assert_eq!(asked.len(), 3);
    for seen in &asked {
        assert_eq!(seen.body["model"], MODEL);
        let tools: Vec<&str> =
            seen.body["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        let foreign: Vec<&&str> = tools.iter().filter(|t| !t.starts_with("mcp__ailsa__")).collect();
        assert!(foreign.is_empty() && tools.len() == 6, "{tools:?}");
        for decoy in DECOYS {
            assert!(!seen.raw.contains(decoy), "{decoy} reached the model");
        }
        // The folder is named to the model; it has to be the neutral one.
        let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
        assert!(user.len() < 4 || !seen.raw.contains(&user), "the user's name reached the model");
    }
    assert!(!real.hook_ran());
    let last: Value = asked[2].body["messages"].clone();
    assert!(last.to_string().contains("image/png"), "the picture reached the model");
}

/// Claude Code keeps copies of pictures beside its transcripts and could tell the model where. Such a path contains the name
/// of the account on this computer.
#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn no_place_on_this_computer_reaches_the_model_and_nothing_is_kept() {
    let script = vec![call("mcp__ailsa__view_picture", "{}"), Reply::Text("I see.")];
    let real = Real::with_key(Options::default(), script);
    assert_eq!(real.stage.play(real.provider.clone(), plan(MODEL)), StopCause::Finished);
    let mut kept = Vec::new();
    let mut open = vec![real.folder.path().join("config")];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
                continue;
            }
            let content = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            let picture = path.extension().is_some_and(|e| e == "png");
            if picture || ["Solve this.", "I see.", "view_picture"].iter().any(|said| content.contains(said)) {
                kept.push(path);
            }
        }
    }
    let told: String = real.service.asked().iter().map(|s| s.body.to_string()).collect();
    let place = real.folder.path().file_name().unwrap().to_string_lossy().into_owned();
    let around = told.find(&place).map(|i| told[i.saturating_sub(200)..(i + 300).min(told.len())].to_owned());
    assert!(told.contains("\"image\""), "the picture was sent");
    assert_eq!(around, None, "a place on this computer reached the model");
    assert_eq!(kept, Vec::<PathBuf>::new());
}

#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn a_refusal_stays_a_refusal() {
    let refusal = || Reply::Refusal { said_before: "" };
    let real = Real::with_key(Options::default(), vec![refusal(), refusal(), refusal()]);
    let cause = real.stage.play(real.provider.clone(), plan(MODEL));
    assert_eq!(
        cause,
        StopCause::Refused { category: Some("bio".into()), explanation: Some("This request was flagged.".into()) }
    );
    assert!(real.service.asked().iter().all(|s| s.body["model"] == MODEL), "asked another model");
}

#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn a_message_in_the_middle_and_the_news_arrive() {
    let script = vec![call("mcp__ailsa__engine_run", r#"{"ms":600}"#), Reply::Text("I see.")];
    let real = Real::with_key(Options::default(), script);
    let run = real.stage.start(real.provider.clone(), plan(MODEL));
    real.stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.say("Mind the ring strain.");
    *real.stage.news.lock().unwrap() = Some("Link 0.93/163.11 is now held back.".into());
    assert_eq!(run.wait(Duration::from_secs(30)), Some(StopCause::Finished));
    let second = &real.service.asked()[1].raw;
    assert!(second.contains("Mind the ring strain.") && second.contains("0.93/163.11 is now held back"), "{second}");
}

#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn stopping_and_going_on_later() {
    let real = Real::with_key(Options::default(), vec![call("mcp__ailsa__engine_run", r#"{"ms":60000}"#)]);
    let run = real.stage.start(real.provider.clone(), plan(MODEL));
    real.stage.wait_until("the engine", |e| e.iter().any(|e| matches!(e, RunEvent::CallProgress { .. })));
    run.stop();
    assert_eq!(run.wait(Duration::from_secs(20)), Some(StopCause::Stopped));
    assert!(real.stage.transcript().contains("\"text\":\"Stopped.\""), "the engine was told");

    let lines = real.stage.lines.lock().unwrap().clone();
    let past = desk_ai::Past::read(lines.iter().map(String::as_str));
    let host = real.stage.host();
    let run = real.stage.engine.resume(real.provider.clone(), plan(MODEL), host, past, Some("Go on.".into()));
    assert_eq!(run.wait(Duration::from_secs(30)), Some(StopCause::Finished));
    let last = real.service.asked().pop().unwrap().raw;
    for part in ["Solve this.", "You called engine_run", "continues in a new conversation", "Go on."] {
        assert!(last.contains(part), "{part} is missing: {last}");
    }
}

/// A key helper is set up in the user's settings. Reading them must not let the rest in.
#[test]
#[cfg_attr(not(claude_code_is_here), ignore = "skipped: Claude Code is not installed")]
fn signing_in_with_a_key_helper_works_and_stays_isolated() {
    let account = |config: &Path| {
        let path = config.join("settings.json");
        let mut settings: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        settings["apiKeyHelper"] = "echo sk-from-helper".into();
        std::fs::write(path, settings.to_string()).unwrap();
        // A key in the environment of whoever tests would win over the helper.
        vec![("ANTHROPIC_API_KEY".into(), "".into())]
    };
    let script = vec![call("mcp__ailsa__links_set", r#"{"id":"l1"}"#)];
    let real = Real::new(Options::default(), script, account);
    assert_eq!(real.stage.play(real.provider.clone(), plan(MODEL)), StopCause::Finished);
    assert_eq!(real.stage.bench.names(), ["links.set"]);
    let sent: String = real.service.asked().iter().map(|s| s.raw.clone()).collect();
    for decoy in DECOYS {
        assert!(!sent.contains(decoy), "{decoy} reached the model");
    }
    assert!(!real.hook_ran());
}
