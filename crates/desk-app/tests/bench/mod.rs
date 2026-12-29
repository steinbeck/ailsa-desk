//! An app with the example that comes with it, for tests that read spectra.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use desk_app::app::{App, Event, Places};
use desk_app::chem::ChemProgram;
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Id, Spectrum, SpectrumKind, Stored};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

pub struct Bench {
    pub app: Arc<App>,
    _events: Receiver<Event>,
    pub folder: tempfile::TempDir,
}

/// An open project without anything in it.
pub fn empty() -> Bench {
    with(None)
}

/// The same with the chemistry service; none where it is not installed. In CI its absence is a failure.
pub fn with_chemistry() -> Option<Bench> {
    let folder = std::env::var_os("AILSA_DESK_CHEM_RUNTIME").map(PathBuf::from).filter(|p| p.is_dir());
    let chem = folder.and_then(|folder| ChemProgram::in_folder(&folder).ok());
    assert!(chem.is_some() || std::env::var_os("AILSA_DESK_REQUIRE_CHEM").is_none(), "the chemistry is missing");
    if chem.is_none() {
        eprintln!("skipped: no chemistry service");
    }
    chem.map(|chem| with(Some(chem)))
}

fn with(chem: Option<ChemProgram>) -> Bench {
    let folder = tempfile::tempdir().unwrap();
    let (tell, events) = channel();
    let places = Places {
        data: folder.path().join("data"),
        scratch: folder.path().join("scratch"),
        lsd: None,
        surge: None,
        chem,
        example: None,
    };
    let app = App::new(places, tell);
    app.live.switch(&app, false);
    app.new_project().unwrap();
    Bench { app, _events: events, folder }
}

pub fn example_archive() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/example/example-1.zip")
}

/// The six spectra of the example (nmrXiv S3041).
pub fn example() -> Bench {
    let bench = empty();
    bench.run(Command::DataImport { paths: vec![example_archive().to_string_lossy().into_owned()] });
    bench
}

impl Bench {
    pub fn attempt(&self, command: Command) -> Result<Vec<Id>, Refusal> {
        self.app.run(&Actor::Human, command, None).map(|r| r.created)
    }

    pub fn run(&self, command: Command) -> Vec<Id> {
        self.attempt(command).unwrap()
    }

    pub fn spectrum(&self, kind: SpectrumKind) -> Spectrum {
        self.app.state().unwrap().all::<Spectrum>().find(|s| s.kind == kind).cloned().unwrap()
    }

    pub fn get<T: Stored>(&self, id: &Id) -> T {
        self.app.state().unwrap().get::<T>(id).cloned().unwrap()
    }

    pub fn steps(&self) -> u64 {
        self.app.with_desk(|desk| Ok(desk.journal().last_step())).unwrap()
    }

    pub fn ask(&self, method: &str, params: Value) -> Value {
        match handle(&self.app, method, params).unwrap() {
            Reply::Json(value) => value,
            Reply::Data(..) => panic!("{method} answers with numbers"),
        }
    }

    pub fn numbers(&self, method: &str, params: Value) -> (Value, Vec<f32>) {
        match handle(&self.app, method, params).unwrap() {
            Reply::Data(head, bytes) => (head, floats(&bytes)),
            Reply::Json(_) => panic!("{method} answers without numbers"),
        }
    }

    pub fn shown(&self, id: &Id) -> (Value, Vec<f32>) {
        self.numbers("spectrum.data", json!({ "spectrum": id }))
    }
}

pub fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

/// Largest difference relative to the largest value.
pub fn difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let most = a.iter().fold(1e-30f32, |m, v| m.max(v.abs()));
    a.iter().zip(b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs())) / most
}
