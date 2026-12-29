//! What a person can read about a run: whose words are whose, what is behind a step, and the instructions it followed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::secret::MemoryKeys;
use desk_ai_check::service::{Options, Reply, Service};
use desk_ai_check::stage::MARKER;
use desk_app::ai::Equipment;
use desk_app::app::{App, Places};
use desk_app::rpc::{Reply as Answer, handle};
use desk_core::exec::Refusal;
use desk_core::model::{AiRun, Id};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Patience, not a measure: on Windows a computer of the CI needed 25 s for what otherwise takes one, because its disk was busy.
const LONG: Duration = Duration::from_secs(90);

struct Desk {
    app: Arc<App>,
    _folder: tempfile::TempDir,
}

impl Desk {
    /// An empty project whose service is the stand-in, with the agreement of the person.
    fn new(service: &Service) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let places = Places {
            data: folder.path().join("data"),
            scratch: folder.path().join("scratch"),
            lsd: None,
            surge: None,
            chem: None,
            example: None,
        };
        let equipment = Equipment {
            keys: Box::new(MemoryKeys::default()),
            bridge: (PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge")), vec![]),
            extra: vec![],
        };
        let app = App::with(places, channel().0, equipment);
        app.live.switch(&app, false);
        app.new_project().unwrap();
        let desk = Self { app, _folder: folder };
        let way = json!({ "by": "claude_api", "address": service.address });
        desk.ask("settings.set", json!({ "ai": { "services": { "claude_api": { "way": way } } } }));
        desk.ask("ai.key.set", json!({ "service": "claude_api", "key": MARKER }));
        let needs = desk.ask("ai.needs", json!({ "service": "claude_api" }));
        let args = json!({ "recipient": needs["recipient"], "address": needs["address"], "kinds": needs["kinds"] });
        desk.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } }));
        desk
    }

    fn try_to(&self, method: &str, params: Value) -> Result<Value, Refusal> {
        match handle(&self.app, method, params)? {
            Answer::Json(value) => Ok(value),
            Answer::Data(..) => panic!("{method}"),
        }
    }

    fn ask(&self, method: &str, params: Value) -> Value {
        self.try_to(method, params).unwrap_or_else(|r| panic!("{method}: {}", r.text.en))
    }

    /// Starts a run and waits for its end.
    fn play(&self, mut wanted: Value) -> Id {
        wanted["service"] = json!("claude_api");
        let id: Id = serde_json::from_value(self.ask("ai.start", wanted)["run"].clone()).unwrap();
        let begun = Instant::now();
        while self.run(&id).state.is_live() {
            assert!(begun.elapsed() < LONG, "{:?}", self.run(&id));
            std::thread::sleep(Duration::from_millis(5));
        }
        id
    }

    fn run(&self, id: &Id) -> AiRun {
        self.app.state().unwrap().get::<AiRun>(id).cloned().unwrap()
    }

    /// Who speaks, and the words.
    fn said(&self, id: &Id) -> Vec<(String, String)> {
        let lines = self.ask("ai.transcript", json!({ "run": id }));
        let said = lines.as_array().unwrap().iter().filter(|l| l["line"] == "said");
        said.map(|l| (l["by"].as_str().unwrap().to_owned(), l["text"].as_str().unwrap().to_owned())).collect()
    }
}

#[test]
fn nobody_is_quoted_with_the_task_the_app_gives() {
    let service = Service::start(Options::default(), []);
    let desk = Desk::new(&service);
    for (message, by) in [(json!(null), "app"), (json!("  "), "app"), (json!("It smells of camphor."), "user")] {
        let id = desk.play(json!({ "message": message }));
        let said = desk.said(&id);
        assert_eq!((said.len(), said[0].0.as_str()), (1, by), "{message}: {said:?}");
        let sent = service.asked().last().unwrap().raw.clone();
        assert!(sent.contains(&said[0].1), "the AI gets the same words either way");
    }
}

#[test]
fn behind_a_step_is_what_was_asked_for_and_what_was_answered() {
    let note = |text: &str, why: &str| ("notes_add", json!({ "text": text, "why": why }).to_string());
    let service = Service::start(
        Options::default(),
        [
            Reply::Calls(vec![
                ("case_look", "{}".into()),
                note("first", "one"),
                note("second", "two"),
                ("notes_add", json!({ "text": "third" }).to_string()),
                ("atoms_remove", json!({ "atoms": ["a99"], "why": "gone" }).to_string()),
            ]),
            Reply::Text("Done."),
        ],
    );
    let desk = Desk::new(&service);
    let id = desk.play(json!({}));

    let steps = desk.ask("journal", json!({}));
    let notes: Vec<&Value> = steps.as_array().unwrap().iter().filter(|s| s["command"] == "notes.add").collect();
    assert_eq!(notes.len(), 3);
    for (step, text) in notes.iter().zip(["first", "second", "third"]) {
        let entry = desk.ask("journal.entry", json!({ "step": step["step"] }));
        assert_eq!(entry["command"]["args"]["text"], text);
        assert_eq!(entry["changes"].as_array().unwrap().len(), 1, "{entry}");
        let called = desk.ask("ai.call", json!({ "run": id, "step": step["step"] }));
        assert_eq!((&called["tool"], &called["input"]["text"]), (&json!("notes_add"), &json!(text)), "{called}");
        assert!(!called["is_error"].as_bool().unwrap() && called["answer"].as_str().is_some_and(|a| !a.is_empty()));
    }

    // Looks and refused steps left nothing in the record; they are found by the name of the call.
    let lines = desk.ask("ai.transcript", json!({ "run": id }));
    let named = |tool: &str| {
        let line = lines.as_array().unwrap().iter().find(|l| l["line"] == "call" && l["tool"] == tool).unwrap();
        desk.ask("ai.call", json!({ "run": id, "call": line["call"] }))
    };
    assert!(named("case_look")["answer"].as_str().unwrap().contains("Formula"), "{}", named("case_look"));
    let refused = named("atoms_remove");
    assert!(refused["is_error"].as_bool().unwrap() && refused["answer"].as_str().unwrap().contains("a99"), "{refused}");

    // A step of the person has no call, and a step that does not exist is nothing.
    let first = &steps[0]["step"];
    assert_eq!(desk.ask("ai.call", json!({ "run": id, "step": first })), json!(null));
    assert_eq!(desk.ask("journal.entry", json!({ "step": 999 })), json!(null));
}

#[test]
fn the_instructions_of_a_run_are_those_it_was_given() {
    let service = Service::start(Options::default(), []);
    let desk = Desk::new(&service);
    let now = desk.ask("ai.instructions", json!({ "language": "en" }));
    assert_eq!((&now["role"], &now["is_current"], &now["model"]), (&json!("solver"), &json!(true), &json!(null)));
    assert!(now["text"].as_str().unwrap().starts_with("You determine the constitution of an organic compound"));
    let other = desk.ask("ai.instructions", json!({ "role": "reviewer", "language": "en" }));
    assert_ne!((&other["text"], &other["version"]), (&now["text"], &now["version"]));

    let id = desk.play(json!({ "language": "en" }));
    let of_run = desk.ask("ai.instructions", json!({ "run": id, "language": "en" }));
    assert_eq!((&of_run["text"], &of_run["version"]), (&now["text"], &now["version"]));
    assert_eq!(
        (of_run["version"].as_str(), &of_run["model"]),
        (Some(&*desk.run(&id).strategy), &json!("claude-opus-5-6"))
    );
    // What the service got is what the window shows.
    let sent = service.asked()[0].body["system"].to_string();
    let line = now["text"].as_str().unwrap().lines().find(|l| l.len() > 60).unwrap();
    assert!(sent.contains(&json!(line).to_string().trim_matches('"').to_owned()), "{line}");
    // The version stands in the record, with the model.
    let steps = desk.ask("journal", json!({}));
    let texts: Vec<&str> = steps.as_array().unwrap().iter().filter_map(|s| s["text"]["en"].as_str()).collect();
    let version = now["version"].as_str().unwrap();
    assert!(texts.iter().any(|t| t.starts_with("AI started") && t.contains(version)), "{texts:?}");
    assert_eq!(desk.try_to("ai.instructions", json!({ "run": "ai9" })).unwrap_err().code, "not_found");
}
