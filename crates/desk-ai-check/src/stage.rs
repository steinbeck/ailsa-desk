//! The app as a run sees it, in small: four tools, something the user changed, and ears.

use desk_ai::prices::Price;
use desk_ai::provider::Patience;
use desk_ai::provider::{anthropic, openai};
use desk_ai::{
    Call, Engine, Host, Nature, Plan, Png, Provider, Run, RunEvent, Secret, StopCause, ToolOutput, ToolSpec, Tools,
    Verdict,
};
use desk_core::command::Command;
use desk_core::model::{AiState, Wish};
use desk_core::text::Text;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Key that must not turn up anywhere.
pub const MARKER: &str = "sk-MARKER-8c1f2a77-do-not-leak";

/// The instructions; long enough that a server with a small context has to cut them.
pub fn instructions() -> String {
    format!("You determine structures from NMR data. {}", "Say what you see before you decide. ".repeat(200))
}

#[derive(Default)]
pub struct Bench {
    pub calls: Mutex<Vec<(String, Value)>>,
}

impl Bench {
    pub fn names(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|(n, _)| n.clone()).collect()
    }
}

/// A valid picture without content that matters: left half red, right half blue.
pub fn picture() -> Png {
    Png(include_bytes!("../data/halves.png").to_vec())
}

/// What the stage tool wants to have agreed to if the link is called `human`.
pub fn human_wish() -> Wish {
    Wish {
        command: Command::BondsRemove { bonds: vec!["b1".into()] },
        text: Text::same("The user decided this."),
        changes: Vec::new(),
        more: 0,
        why: None,
        step: None,
    }
}

impl Tools for Bench {
    fn list(&self) -> Vec<ToolSpec> {
        let tool = |name: &str, description: &str, input: Value, nature: Nature| ToolSpec {
            name: name.into(),
            description: description.into(),
            input,
            output: None,
            nature,
        };
        let read = Nature { read_only: true, destructive: false, idempotent: true };
        let nothing = json!({ "type": "object", "properties": {}, "additionalProperties": false });
        let one = |field: &str, kind: &str| json!({ "type": "object", "properties": { field: { "type": kind } }, "required": [field] });
        vec![
            ToolSpec {
                output: Some(json!({ "type": "object", "properties": { "formula": { "type": "string" } } })),
                ..tool("project.state", "The state of the project.", nothing.clone(), read)
            },
            tool("links.set", "Changes a link.", one("id", "string"), Nature { idempotent: true, ..Nature::default() }),
            tool("view.picture", "A picture of a spectrum.", nothing.clone(), read),
            tool("engine.run", "Runs an engine for some milliseconds.", one("ms", "integer"), Nature::default()),
            tool("app.mistake", "Fails because of a mistake in the app.", nothing, Nature::default()),
        ]
    }

    fn call(&self, name: &str, input: Value, call: &Call) -> ToolOutput {
        self.calls.lock().unwrap().push((name.to_owned(), input.clone()));
        match name {
            "project.state" => ToolOutput {
                data: Some(json!({ "formula": "C10H16O" })),
                ..ToolOutput::text("{\"formula\":\"C10H16O\"}")
            },
            "links.set" => match input["id"].as_str() {
                // Something a person decided.
                Some("human") => match call.wish(human_wish()) {
                    Some(Verdict::Agreed) => ToolOutput::text("Changed as agreed."),
                    Some(Verdict::Declined(remark)) => {
                        ToolOutput::error(format!("Not wanted: {}", remark.unwrap_or_default()))
                    }
                    None => ToolOutput::error("Nobody to ask."),
                },
                Some(id) => ToolOutput::text(format!("Link {id} is held back.")),
                None => ToolOutput::error("`id` is missing."),
            },
            "view.picture" => ToolOutput { images: vec![picture()], ..ToolOutput::text("HMBC") },
            "engine.run" => {
                let all = input["ms"].as_u64().unwrap_or(0);
                let begun = Instant::now();
                while begun.elapsed() < Duration::from_millis(all) {
                    if call.is_cancelled() {
                        return ToolOutput::error("Stopped.");
                    }
                    #[allow(clippy::cast_precision_loss)]
                    call.progress(begun.elapsed().as_millis() as f64, Some(all as f64), "searching");
                    // Engines report the same number twice or start again with another combination.
                    call.progress(0.0, None, "next combination");
                    std::thread::sleep(Duration::from_millis(10));
                }
                ToolOutput::text("4 structures")
            }
            _ => panic!("a mistake on purpose"),
        }
    }

    fn unknown(&self, name: &str) -> Option<ToolOutput> {
        name.contains("database").then(|| {
            self.calls.lock().unwrap().push(("unknown".into(), name.into()));
            ToolOutput::error("There is no database here.")
        })
    }
}

/// Everything around a run.
pub struct Stage {
    pub engine: Engine,
    pub bench: Arc<Bench>,
    pub events: Arc<Mutex<Vec<RunEvent>>>,
    pub lines: Arc<Mutex<Vec<String>>>,
    /// What the user changed; handed out once.
    pub news: Arc<Mutex<Option<String>>>,
    /// News handed out and answers begun, in their order.
    pub order: Arc<Mutex<Vec<&'static str>>>,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            engine: Engine::new().unwrap(),
            bench: Arc::default(),
            events: Arc::default(),
            lines: Arc::default(),
            news: Arc::default(),
            order: Arc::default(),
        }
    }
}

pub fn plan(model: &str) -> Plan {
    Plan {
        model: model.into(),
        effort: None,
        system: instructions(),
        strategy: "test-1".into(),
        limit_usd: None,
        limit_tokens: None,
        may_ask: true,
    }
}

impl Stage {
    pub fn host(&self) -> Host {
        let (news, events, lines) = (self.news.clone(), self.events.clone(), self.lines.clone());
        let (told, began) = (self.order.clone(), self.order.clone());
        Host {
            asking: Arc::new(|| false),
            tools: self.bench.clone(),
            news: Arc::new(move || {
                let news = news.lock().unwrap().take();
                told.lock().unwrap().extend(news.is_some().then_some("news"));
                news
            }),
            turn: Arc::new(move || began.lock().unwrap().push("turn")),
            events: Arc::new(move |e| events.lock().unwrap().push(e)),
            transcript: Arc::new(move |l| lines.lock().unwrap().push(l)),
        }
    }

    pub fn start(&self, provider: Arc<dyn Provider>, plan: Plan) -> Run {
        self.engine.start(provider, plan, self.host(), "Solve this.")
    }

    /// Runs to the end.
    pub fn play(&self, provider: Arc<dyn Provider>, plan: Plan) -> StopCause {
        self.start(provider, plan).wait(Duration::from_secs(60)).expect("the run does not end")
    }

    pub fn states(&self) -> Vec<AiState> {
        let events = self.events.lock().unwrap();
        events
            .iter()
            .filter_map(|e| if let RunEvent::State { state } = e { Some(state.clone()) } else { None })
            .collect()
    }

    pub fn wait_until(&self, what: &str, mut ready: impl FnMut(&[RunEvent]) -> bool) {
        let begun = Instant::now();
        while !ready(&self.events.lock().unwrap()) {
            assert!(begun.elapsed() < Duration::from_secs(60), "waited in vain for: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn wait_for_state(&self, state: &AiState) {
        self.wait_until(&format!("{state:?}"), |events| {
            events.iter().rev().find_map(|e| if let RunEvent::State { state } = e { Some(state) } else { None })
                == Some(state)
        });
    }

    pub fn transcript(&self) -> String {
        self.lines.lock().unwrap().join("\n")
    }

    /// The text of all pieces the user saw and that still counts.
    pub fn shown(&self) -> String {
        let mut parts: std::collections::BTreeMap<u64, String> = std::collections::BTreeMap::new();
        for e in self.events.lock().unwrap().iter() {
            match e {
                RunEvent::Text { part, more } => parts.entry(*part).or_default().push_str(more),
                RunEvent::Withdrawn { part } => drop(parts.remove(part)),
                _ => {}
            }
        }
        parts.into_values().collect::<Vec<_>>().join("|")
    }
}

/// Quick attempts, so that tests of failures do not take long.
pub fn patience() -> Patience {
    Patience { attempts: 3, wait: Duration::from_millis(5), silence: Duration::from_millis(1500) }
}

pub fn claude_api(address: &str) -> Arc<dyn Provider> {
    let mut settings = anthropic::Settings::claude(Secret::new(MARKER));
    address.clone_into(&mut settings.base);
    settings.patience = patience();
    Arc::new(anthropic::Anthropic::new(settings))
}

pub fn openai_like(address: &str, profile: openai::Profile) -> openai::Settings {
    let mut settings = openai::Settings::new(profile, Some(format!("{address}/v1")), Some(Secret::new(MARKER)));
    settings.patience = patience();
    settings.price = Some(Price { input: 1.0, output: 4.0, ..Price::default() });
    settings
}
