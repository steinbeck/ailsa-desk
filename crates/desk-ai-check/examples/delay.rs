//! Where the time goes before the first request of a run leaves the computer. Prints a table; asks no AI.
//!
//! ```text
//! cargo run -p desk-ai-check --example delay [folder for the projects]
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::Provider;
use desk_ai::provider::openai::{OpenAi, Profile, Settings};
use desk_ai::secret::{KeyStore, MemoryKeys, SystemKeys};
use desk_ai_check::service::{Options, Service};
use desk_ai_check::stage::{MARKER, Stage, claude_api, plan};
use desk_app::ai::Equipment;
use desk_app::app::{App, Places};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::model::{Actor, AiRun, Id};
use desk_core::store::Store;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

fn row(what: &str, mut times: Vec<Duration>) {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let first = times.first().copied().unwrap_or_default();
    times.sort();
    let at = |q: f64| times.get(((times.len() - 1) as f64 * q) as usize).copied().unwrap_or_default();
    println!(
        "{what:58} n {:3}  first {:9.2}  median {:9.2}  p90 {:9.2}  most {:9.2} ms",
        times.len(),
        ms(first),
        ms(at(0.5)),
        ms(at(0.9)),
        ms(at(1.0))
    );
}

fn each(n: usize, mut act: impl FnMut(usize)) -> Vec<Duration> {
    (0..n)
        .map(|i| {
            let begun = Instant::now();
            act(i);
            begun.elapsed()
        })
        .collect()
}

fn files(folder: &Path) {
    let name = |i: usize| folder.join(format!("small-{i}"));
    let make = |i: usize, flush: bool| {
        let mut file = std::fs::File::create(name(i)).unwrap();
        file.write_all(&[7; 4096]).unwrap();
        if flush {
            file.sync_all().unwrap();
        }
    };
    row("file: create, write 4 kB, close", each(40, |i| make(i, false)));
    row("file: delete", each(40, |i| std::fs::remove_file(name(i)).unwrap()));
    row("file: create, write 4 kB, flush to the disk, close", each(40, |i| make(i, true)));
    each(40, |i| std::fs::remove_file(name(i)).unwrap());
    let mut kept = std::fs::File::create(folder.join("kept")).unwrap();
    let flushed = each(40, |_| {
        kept.write_all(&[7; 4096]).unwrap();
        kept.sync_all().unwrap();
    });
    row("file: write 4 kB to an open one, flush to the disk", flushed);
}

fn database(folder: &Path) {
    for (journal, sync) in [
        ("DELETE", "FULL"),
        ("TRUNCATE", "FULL"),
        ("PERSIST", "FULL"),
        ("WAL", "FULL"),
        ("DELETE", "NORMAL"),
        ("DELETE", "OFF"),
    ] {
        let db = Connection::open(folder.join(format!("{journal}-{sync}.db"))).unwrap();
        db.execute_batch(&format!(
            "PRAGMA journal_mode = {journal}; PRAGMA synchronous = {sync}; CREATE TABLE t (a INTEGER PRIMARY KEY, b TEXT);"
        ))
        .unwrap();
        let text = "x".repeat(1500);
        let insert = |_| assert_eq!(db.execute("INSERT INTO t (b) VALUES (?1)", [&text]).unwrap(), 1);
        row(&format!("SQLite: one insert, journal {journal}, synchronous {sync}"), each(40, insert));
    }
}

fn steps(folder: &Path) {
    let begun = Instant::now();
    let store = Store::create(&folder.join("steps.ailsadesk")).unwrap();
    row("project: create the file", vec![begun.elapsed()]);
    let mut desk = Desk::new(store, Box::new(|| "2026-12-29T00:00:00Z".into())).unwrap();
    let note = |i: usize| Command::NotesAdd { about: None, text: format!("Note {i}") };
    row("project: one step", each(40, |i| drop(desk.run(&Actor::Human, note(i), None).unwrap())));
    row(
        "project: one line of a transcript",
        each(40, |_| assert!(desk.store().add_line("ai1", "{\"x\":1}").unwrap() > 0)),
    );
}

fn network() {
    let service = Service::start(Options::default(), []);
    let port = service.address.rsplit(':').next().unwrap().to_owned();
    let stage = Stage::default();
    let first_request = |address: &str| {
        let before = service.asked().len();
        let begun = Instant::now();
        let run = stage.start(claude_api(address), plan("claude-opus-5-6"));
        while service.asked().len() == before {
            assert!(begun.elapsed() < Duration::from_secs(60), "no request to {address}");
            std::thread::sleep(Duration::from_millis(1));
        }
        let took = begun.elapsed();
        run.wait(Duration::from_secs(60));
        took
    };
    row("run without a project: first request, 127.0.0.1", (0..8).map(|_| first_request(&service.address)).collect());
    let localhost = format!("http://localhost:{port}");
    row("run without a project: first request, localhost", (0..8).map(|_| first_request(&localhost)).collect());
    // No address of an AI: only the way there is of interest, with the proxy of the system and the certificates.
    for address in ["http://nobody.invalid/v1", "https://nobody.invalid/v1", "https://example.com/v1"] {
        let look = |_| {
            let settings = Settings::new(Profile::Other, Some(address.to_owned()), None);
            let provider: Arc<dyn Provider> = Arc::new(OpenAi::new(settings));
            drop(stage.engine.check(provider.as_ref()));
        };
        row(&format!("connection: {address}"), each(4, look));
    }
}

fn key_store() {
    row(
        "key store of the system: look for a key that is not there",
        each(5, |_| drop(SystemKeys.get("ailsa-delay-test"))),
    );
}

struct Ready {
    app: Arc<App>,
    service: Service,
}

impl Ready {
    fn new(folder: PathBuf) -> Self {
        let places = Places {
            data: folder.join("data"),
            scratch: folder.join("scratch"),
            lsd: None,
            surge: None,
            chem: None,
            example: None,
        };
        let equipment =
            Equipment { keys: Box::new(MemoryKeys::default()), bridge: (PathBuf::new(), vec![]), extra: vec![] };
        let app = App::with(places, channel().0, equipment);
        app.live.switch(&app, false);
        app.new_project().unwrap();
        let all = Self { app, service: Service::start(Options::default(), []) };
        let way = json!({ "by": "claude_api", "address": all.service.address });
        all.ask("settings.set", json!({ "ai": { "services": { "claude_api": { "way": way } } } }));
        all.ask("ai.key.set", json!({ "service": "claude_api", "key": MARKER }));
        let needs = all.ask("ai.needs", json!({ "service": "claude_api" }));
        let args = json!({ "recipient": needs["recipient"], "address": needs["address"], "kinds": needs["kinds"] });
        all.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } }));
        all
    }

    fn ask(&self, method: &str, params: Value) -> Value {
        match handle(&self.app, method, params).unwrap_or_else(|r| panic!("{method}: {}", r.text.en)) {
            Reply::Json(value) => value,
            Reply::Data(..) => panic!("{method}"),
        }
    }

    /// Until the first request, and until the run is over.
    fn play(&self) -> (Duration, Duration) {
        let before = self.service.asked().len();
        let begun = Instant::now();
        let started = self.ask("ai.start", json!({ "service": "claude_api" }));
        let id: Id = serde_json::from_value(started["run"].clone()).unwrap();
        while self.service.asked().len() == before {
            assert!(begun.elapsed() < Duration::from_secs(120), "no request");
            std::thread::sleep(Duration::from_millis(1));
        }
        let first = begun.elapsed();
        while self.app.state().unwrap().get::<AiRun>(&id).unwrap().state.is_live() {
            assert!(begun.elapsed() < Duration::from_secs(120), "no end");
            std::thread::sleep(Duration::from_millis(1));
        }
        (first, begun.elapsed())
    }
}

fn runs(folder: &Path) {
    let begun = Instant::now();
    let ready = Ready::new(folder.join("alone"));
    row("app: start, new project, settings, agreement", vec![begun.elapsed()]);
    let (first, whole): (Vec<_>, Vec<_>) = (0..10).map(|_| ready.play()).unzip();
    row("run in a project: first request", first);
    row("run in a project: to its end", whole);
    let together: Vec<_> = std::thread::scope(|s| {
        let one = |i: usize| s.spawn(move || Ready::new(folder.join(format!("together-{i}"))).play());
        let all: Vec<_> = (0..4).map(one).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let (first, whole) = together.into_iter().unzip();
    row("four at once, each with its project: first request", first);
    row("four at once, each with its project: to its end", whole);
}

/// The parts of a start, each by one thread and by four at the same time.
fn alone_and_together(folder: &Path) {
    let alone = |act: &(dyn Fn(usize) -> Duration + Sync), n: usize| -> Vec<Duration> {
        std::thread::scope(|s| {
            let all: Vec<_> = (0..n).map(|i| s.spawn(move || (0..5).map(|_| act(i)).collect::<Vec<_>>())).collect();
            all.into_iter().flat_map(|t| t.join().unwrap()).collect()
        })
    };
    let timed = |act: &dyn Fn()| {
        let begun = Instant::now();
        act();
        begun.elapsed()
    };
    let small = |_: usize| timed(&|| drop((0..200_000).map(|i| vec![i; 8]).collect::<Vec<_>>()));
    let schema = |_: usize| timed(&|| assert!(whole_schema() > 0));
    let service = Service::start(Options::default(), []);
    let quiet = |_: usize| {
        let stage = Stage::default();
        let begun = Instant::now();
        stage.play(claude_api(&service.address), plan("claude-opus-5-6"));
        begun.elapsed()
    };
    let project = |i: usize| {
        let name = format!("part-{i}-{:?}.ailsadesk", Instant::now()).replace([':', ' ', '{', '}'], "");
        timed(&|| {
            let store = Store::create(&folder.join(&name)).unwrap();
            let mut desk = Desk::new(store, Box::new(|| "2026-12-29T00:00:00Z".into())).unwrap();
            for _ in 0..5 {
                desk.run(&Actor::Human, Command::NotesAdd { about: None, text: "x".into() }, None).unwrap();
            }
        })
    };
    // The same without SQLite: a small file of one's own, written and flushed, or only written.
    let write = |i: usize, flush: bool| {
        let name = folder.join(format!("raw-{i}-{flush}"));
        timed(&|| {
            let mut file = std::fs::File::create(&name).unwrap();
            for _ in 0..30 {
                file.write_all(&[7; 4096]).unwrap();
                if flush {
                    file.sync_all().unwrap();
                }
            }
        })
    };
    let flushed = |i: usize| write(i, true);
    let written = |i: usize| write(i, false);
    let engine = |_: usize| timed(&|| drop(desk_ai::Engine::new().unwrap()));
    let parts: [(&str, &(dyn Fn(usize) -> Duration + Sync)); 7] = [
        ("200,000 small allocations", &small),
        ("schema of all commands", &schema),
        ("run without a project, to its end", &quiet),
        ("new project and five steps", &project),
        ("start and end of the runtime", &engine),
        ("30 writes to one file, each flushed", &flushed),
        ("30 writes to one file, not flushed", &written),
    ];
    for (name, act) in parts {
        for n in [1, 2, 4] {
            row(&format!("{n} at once: {name}"), alone(act, n));
        }
    }
}

fn whole_schema() -> usize {
    schemars::schema_for!(Command).to_value().to_string().len()
}

fn main() {
    let place = std::env::args().nth(1).map_or_else(std::env::temp_dir, PathBuf::from);
    std::fs::create_dir_all(&place).unwrap();
    let folder = tempfile::tempdir_in(&place).unwrap();
    println!("in {}", place.display());
    files(folder.path());
    database(folder.path());
    steps(folder.path());
    alone_and_together(folder.path());
    runs(folder.path());
    network();
    key_store();
}
