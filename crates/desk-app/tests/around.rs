//! What surrounds the work: settings, recent projects, the end of the app at a bad moment.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_app::app::{App, Event, Places};
use desk_app::rpc::{Reply, handle};
use desk_app::wire::{Frame, read_frame, write_frame};
use serde_json::{Value, json};
use std::io::BufReader;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

fn app(data: &Path) -> (Arc<App>, Receiver<Event>) {
    let (tell, events) = channel();
    let places = Places {
        data: data.to_owned(),
        scratch: data.join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    (App::new(places, tell), events)
}

fn ask(app: &Arc<App>, method: &str, params: Value) -> Value {
    match handle(app, method, params) {
        Ok(Reply::Json(value)) => value,
        Ok(Reply::Data(..)) => panic!("{method} gave data"),
        Err(e) => panic!("{method}: {}", e.text.en),
    }
}

fn set_formula(formula: &str) -> Value {
    json!({ "command": { "cmd": "sample.set", "args": { "formula": formula } } })
}

#[test]
fn recent_and_unnamed_projects_can_be_told_apart() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _events) = app(folder.path());
    ask(&app, "project.new", Value::Null);
    ask(&app, "run", set_formula("C14H18O2"));
    let file = folder.path().join("Mein Öl.ailsadesk");
    ask(&app, "project.save_as", json!({ "path": file }));
    ask(&app, "run", set_formula("C14H20O2"));
    // Nothing is done in the second project, something in the third; both are closed without a name.
    ask(&app, "project.new", Value::Null);
    ask(&app, "project.new", Value::Null);
    ask(&app, "run", set_formula("C6H6"));
    ask(&app, "project.close", Value::Null);

    let list = ask(&app, "projects", Value::Null);
    assert_eq!(list["recent"][0]["name"], "Mein Öl.ailsadesk");
    assert_eq!(list["recent"][0]["formula"], "C14H20O2");
    assert_eq!(list["unsaved"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["unsaved"][0]["formula"], "C6H6");
    assert_eq!(list["unsaved"][0]["interrupted"], false);
    assert_eq!(list["unsaved"][0]["last"]["en"], "Set formula C6H6");

    ask(&app, "project.forget_recent", json!({ "path": file }));
    assert_eq!(ask(&app, "projects", Value::Null)["recent"], json!([]));
    assert!(file.is_file());
}

#[test]
fn limits_for_new_projects_are_recorded_in_them() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _events) = app(folder.path());
    ask(&app, "settings.set", json!({ "search": { "seconds": 300 } }));
    ask(&app, "project.new", Value::Null);
    let snapshot = ask(&app, "snapshot", Value::Null);
    let search = snapshot["entities"].as_array().unwrap().iter().find(|e| e["type"] == "search").unwrap();
    assert_eq!(search["time_limit_s"], 300);
}

#[test]
fn the_report_holds_no_names() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _events) = app(folder.path());
    ask(&app, "project.new", Value::Null);
    ask(&app, "run", json!({ "command": { "cmd": "project.set", "args": { "title": "Brucine" } } }));
    assert!(
        handle(&app, "project.open", json!({ "path": folder.path().join("Brucine from Erika.ailsadesk") })).is_err()
    );
    assert!(
        handle(&app, "run", json!({ "command": { "cmd": "data.import", "args": { "paths": ["/x/Brucine/1"] } } }))
            .is_err()
    );
    // Folders that are gone: the message begins with the name itself, without quotation marks.
    for name in ["Brucine", "raw brucine from erika", "Brucine 7"] {
        let path = folder.path().join(name);
        let import = json!({ "command": { "cmd": "data.import", "args": { "paths": [path] } } });
        assert!(handle(&app, "run", import).is_err());
    }
    // What the window reports knows nothing of quotation marks either; the title is known from the project.
    ask(&app, "diagnostics.note", json!({ "text": "Brucine is broken" }));
    ask(&app, "diagnostics.note", json!({ "text": format!("refused: sk-ant-{}", "AbCdEf012345".repeat(3)) }));
    let report = ask(&app, "diagnostics.report", json!({ "window": { "Shell": "Electron 41" } }));
    let report = report.as_str().unwrap();
    assert!(report.contains("Electron 41") && report.contains("Latest problems (7 of 7)"), "{report}");
    assert!(
        report.contains("cannot be opened") && report.contains("is broken") && report.contains("[key]"),
        "{report}"
    );
    let small = report.to_lowercase();
    assert!(!small.contains("brucine") && !small.contains("erika") && !small.contains("abcdef"), "{report}");
    let place = folder.path().file_name().unwrap().to_str().unwrap();
    assert!(!report.contains("Brucine") && !report.contains("Erika") && !report.contains(place), "{report}");
}

/// A card that cannot be read, as after a power failure, does not hide the project.
#[test]
fn a_project_is_found_without_its_card() {
    let folder = tempfile::tempdir().unwrap();
    let (first, _events) = app(folder.path());
    ask(&first, "project.new", Value::Null);
    ask(&first, "run", set_formula("C6H6"));
    ask(&first, "project.close", Value::Null);
    for entry in std::fs::read_dir(folder.path().join("working")).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "json") {
            std::fs::write(entry.path(), "").unwrap();
        }
    }
    let list = ask(&first, "projects", Value::Null);
    assert_eq!(list["unsaved"][0]["formula"], "C6H6", "{list}");
}

struct Core {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
}

impl Core {
    fn start(data: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ailsa-desk-core"))
            .args(["serve", "--data"])
            .arg(data)
            .env_remove("AILSA_DESK_CHEM_RUNTIME")
            .env_remove("AILSA_DESK_LSD")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Self { child, input, output, next: 1 }
    }

    /// None if the process is gone.
    fn ask(&mut self, method: &str, params: &Value) -> Option<Value> {
        let id = self.next;
        self.next += 1;
        write_frame(&mut self.input, &Frame::Json(json!({ "id": id, "method": method, "params": params }))).ok()?;
        loop {
            let Ok(Some(Frame::Json(message))) = read_frame(&mut self.output) else { return None };
            if message["id"] == id {
                assert!(message["error"].is_null(), "{message}");
                return Some(message["result"].clone());
            }
        }
    }
}

/// The app is killed fifty times while it works. Every step that was confirmed is there afterwards, and the app offers to
/// go on.
#[test]
fn killed_at_any_moment_nothing_confirmed_is_lost() {
    let folder = tempfile::tempdir().unwrap();
    let mut confirmed: Vec<String> = Vec::new();
    for round in 0..50_u64 {
        let mut core = Core::start(folder.path());
        if round == 0 {
            core.ask("project.new", &Value::Null).unwrap();
            // A project without any step is not worth an offer.
            core.ask("run", &set_formula("C1H4")).unwrap();
            confirmed.push("Set formula CH4".into());
        } else {
            let list = core.ask("projects", &Value::Null).unwrap();
            let left = &list["unsaved"][0];
            assert_eq!(left["interrupted"], true, "round {round}: {list}");
            core.ask("project.resume", &json!({ "path": left["path"] })).unwrap();
            let steps = core.ask("journal", &json!({})).unwrap();
            let texts: Vec<&str> =
                steps.as_array().unwrap().iter().map(|s| s["text"]["en"].as_str().unwrap()).collect();
            // One more may have reached the disk before its confirmation reached anybody.
            assert!(texts.len() == confirmed.len() || texts.len() == confirmed.len() + 1, "round {round}");
            assert_eq!(texts[..confirmed.len()], confirmed, "round {round}");
            confirmed = texts.into_iter().map(str::to_owned).collect();
        }
        let mut child = core.child;
        // After one to six more confirmed steps and a moment that differs in each round, in the middle of the next one. Counted
        // in steps, not in time, because computers differ.
        let done = Arc::new(AtomicU64::new(0));
        let (seen, wanted) = (Arc::clone(&done), 1 + round % 6);
        let moment = Duration::from_micros(round * 7919 % 9_000);
        let killer = std::thread::spawn(move || {
            while seen.load(Ordering::Acquire) < wanted {
                std::thread::sleep(Duration::from_micros(100));
            }
            let end = Instant::now() + moment;
            while Instant::now() < end {
                std::hint::spin_loop();
            }
            child.kill().unwrap();
            child.wait().unwrap();
        });
        let mut talk = (core.input, core.output, core.next);
        for n in 0.. {
            let formula = format!("C{}H{}", 1 + round, 1 + n % 90);
            let request = json!({ "id": talk.2, "method": "run", "params": set_formula(&formula) });
            if write_frame(&mut talk.0, &Frame::Json(request)).is_err() {
                break;
            }
            let answer = loop {
                match read_frame(&mut talk.1) {
                    Ok(Some(Frame::Json(m))) if m["id"] == talk.2 => break Some(m),
                    Ok(Some(_)) => {}
                    _ => break None,
                }
            };
            talk.2 += 1;
            let Some(answer) = answer else { break };
            if !answer["result"]["step"].is_null() {
                confirmed.push(answer["result"]["text"]["en"].as_str().unwrap().to_owned());
                done.fetch_add(1, Ordering::Release);
            }
        }
        // Should the core have ended by itself, nobody has to wait for more steps.
        done.store(u64::MAX, Ordering::Release);
        killer.join().unwrap();
    }
    assert!(confirmed.len() > 150, "only {} steps in all", confirmed.len());
}
