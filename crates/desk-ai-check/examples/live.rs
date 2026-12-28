//! A small task for a real service, to see that a run works outside of the tests. Uses the tools of the test stage; no
//! project is involved.
//!
//! ```text
//! cargo run -p desk-ai-check --example live -- ollama gemma4:26b [http://localhost:11434]
//! cargo run -p desk-ai-check --example live -- ollama-anthropic gemma4:26b [http://localhost:11434]
//! cargo run -p desk-ai-check --example live -- claude-code claude-haiku-5-5
//! ANTHROPIC_API_KEY=… cargo run -p desk-ai-check --example live -- claude-api claude-haiku-5-5
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::mcp::{Client, Decision, Front, Reception};
use desk_ai::provider::anthropic::{Anthropic, Flavour, Settings};
use desk_ai::provider::openai::{OpenAi, Profile};
use desk_ai::provider::{Patience, claude_code, openai};
use desk_ai::{Past, Plan, Provider, RunEvent, Secret, StopCause, Tools};
use desk_ai_check::stage::Stage;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Nobody;
impl Reception for Nobody {
    fn tools(&self, _: &Client) -> Arc<dyn Tools> {
        panic!("a visitor")
    }
    fn admit(&self, _: &Client, _: Decision) {}
}

const SYSTEM: &str = "You operate a small test program through its tools. Do exactly what is asked, step by step, using the \
                      tools. Answer briefly.";
const FILLER: &str = "Correlation 12.34/163.11, two bonds, intensity 0.42, used. ";
const TASK: &str = "First read the state of the project. Then look at the picture. Then set the link with the id l7. At the \
                    end answer in one line: the molecular formula, the colour of the left half of the picture, the colour \
                    of the right half.";

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [kind, model, rest @ ..] = &arguments[..] else { panic!("which service and which model?") };
    let address = rest.first().cloned().unwrap_or_else(|| "http://localhost:11434".into());
    let stage = Stage::default();
    let folder = tempfile::tempdir().unwrap();
    let mut front = None;
    let provider: Arc<dyn Provider> = match kind.as_str() {
        "ollama" => {
            let mut settings = openai::Settings::new(Profile::Ollama, Some(format!("{address}/v1")), None);
            let probe = stage.engine.wait_for(OpenAi::new(settings.clone()).probe(model));
            println!("probe: {probe:?}");
            settings.images = probe.is_ok_and(|p| p.images);
            Arc::new(OpenAi::new(settings))
        }
        "ollama-anthropic" => Arc::new(Anthropic::new(Settings {
            name: "Ollama".into(),
            base: address,
            flavour: Flavour::Compatible,
            key: None,
            patience: Patience { silence: Duration::from_secs(600), ..Patience::default() },
        })),
        "claude-api" => {
            Arc::new(Anthropic::new(Settings::claude(Secret::new(std::env::var("ANTHROPIC_API_KEY").unwrap()))))
        }
        "claude-code" => {
            let door = Front::open(&stage.engine, folder.path(), Arc::new(Nobody)).unwrap();
            let bridge = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("sample-bridge");
            let bridge = bridge.with_extension(std::env::consts::EXE_EXTENSION);
            let settings =
                claude_code::Settings { program: None, bridge: (bridge, vec!["unused".into()]), extra: vec![] };
            front = Some(door.clone());
            Arc::new(claude_code::ClaudeCode::new(settings, door))
        }
        other => panic!("unknown service {other}"),
    };
    println!("check: {:?}", stage.engine.check(provider.as_ref()));
    let plan = Plan {
        model: model.clone(),
        effort: kind.starts_with("claude").then(|| "low".into()),
        // With LIVE_LONG the instructions do not fit into a small context.
        system: format!(
            "{}{SYSTEM}",
            if std::env::var_os("LIVE_LONG").is_some() { FILLER.repeat(600) } else { String::new() }
        ),
        strategy: "live".into(),
        limit_usd: Some(0.20),
        limit_tokens: None,
        may_ask: false,
    };
    let begun = Instant::now();
    let run = stage.engine.start(provider.clone(), plan.clone(), stage.host(), TASK);
    let cause = run.wait(Duration::from_secs(600)).expect("ten minutes were not enough");
    println!("end: {cause:?} after {:.1} s, {:?}", begun.elapsed().as_secs_f32(), run.usage());
    println!("tools: {:?}", stage.bench.names());
    println!("said: {}", stage.shown());
    for event in stage.events.lock().unwrap().iter() {
        if matches!(event, RunEvent::Plan { .. } | RunEvent::Retrying { .. } | RunEvent::Notice { .. }) {
            println!("event: {event:?}");
        }
    }
    let said = stage.shown().to_lowercase();
    let well = cause == StopCause::Finished
        && ["project.state", "view.picture", "links.set"]
            .iter()
            .all(|t| stage.bench.names().contains(&(*t).to_owned()))
        && ["c10h16o", "red", "blue"].iter().all(|w| said.contains(w));

    // Then once more from the transcript, as after a restart.
    let past = Past::read(stage.lines.lock().unwrap().iter().map(String::as_str));
    let question = "Which link did you set before? Answer with its id only, without using a tool.";
    stage.events.lock().unwrap().clear();
    let run = stage.engine.resume(provider, plan, stage.host(), past, Some(question.into()));
    let cause = run.wait(Duration::from_secs(300)).expect("five minutes were not enough");
    let answer = stage.shown();
    println!("resumed: {cause:?}: {answer}, {:?}", run.usage());
    let remembered = cause == StopCause::Finished && answer.contains("l7");
    drop(front);
    println!("{}", if well && remembered { "PASSED" } else { "FAILED" });
    std::process::exit(i32::from(!(well && remembered)));
}
