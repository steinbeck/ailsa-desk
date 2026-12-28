//! What reaches the core itself: frames, requests and project files.

use desk_app::app::{App, Places};
use desk_app::rpc::{Reply, handle};
use desk_app::wire::{Frame, Request, read_frame, write_frame};
use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::mend::mend;
use desk_core::store::Store;
use std::sync::{Arc, LazyLock};

const NOW: &str = "2026-01-01T00:00:00Z";

fn clock() -> Box<dyn Fn() -> String + Send> {
    Box::new(|| NOW.to_owned())
}

/// The bytes between the window and the core. What can be read has to survive being written again.
pub fn frames(mut data: &[u8]) {
    while let Ok(Some(frame)) = read_frame(&mut data) {
        let mut written = Vec::new();
        write_frame(&mut written, &frame).expect("a frame that was read can be written");
        let again = read_frame(&mut written.as_slice()).expect("and read again");
        assert_eq!(again.as_ref(), Some(&frame));
        let (Frame::Json(message) | Frame::Data(message, _)) = frame;
        let _ = serde_json::from_value::<Request>(message);
    }
}

/// A file somebody calls a project: opened as usual, and put together again as if it were damaged.
pub fn project(data: &[u8]) {
    let into = Store::in_memory().expect("memory");
    if mend(data, &into, NOW).is_ok() {
        let desk = Desk::new(into, clock()).expect("what was put together can be opened");
        assert_eq!(desk.damage(), None);
        whole(&desk);
    }
    let file = tempfile::NamedTempFile::new().expect("a temporary file");
    std::fs::write(file.path(), data).expect("room for it");
    let _ = Store::look(file.path());
    if Store::upgrade(file.path()).is_err() {
        return;
    }
    if let Ok(store) = Store::open(file.path())
        && store.check().is_ok()
        && let Ok(desk) = Desk::new(store, clock())
        && desk.damage().is_none()
    {
        whole(&desk);
    }
}

/// The journal in the file gives the state in memory.
fn whole(desk: &Desk) {
    let last = desk.journal().last_step();
    let loaded = desk.store().load().expect("a readable journal");
    assert!(loaded.damage.is_none());
    assert_eq!(loaded.entries.len() as u64, last);
    let (_, state, mismatch) = desk_core::journal::Journal::replay(loaded.entries);
    assert!(mismatch.is_none());
    assert_eq!(&state, desk.state());
}

/// Requests that would write where the request says, reach the network or start programs are left out: the target runs on
/// ordinary computers.
fn is_harmless(request: &Request) -> bool {
    const LEFT_OUT: &[&str] =
        &["example.open", "export", "live.once", "lsd.save", "lookup.use_file", "lookup.download"];
    let method = request.method.as_str();
    if method.starts_with("project.") || method.starts_with("ai.") || LEFT_OUT.contains(&method) {
        return false;
    }
    let command = request.params.get("command").cloned().map(serde_json::from_value::<Command>);
    !matches!(command, Some(Ok(Command::DataImport { .. } | Command::SearchStart { .. })))
}

struct Stage {
    app: Arc<App>,
    /// Holds the data folder for as long as the program runs.
    folder: tempfile::TempDir,
}

static STAGE: LazyLock<Stage> = LazyLock::new(|| {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let places = Places {
        data: folder.path().join("data"),
        scratch: folder.path().join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    let app = App::new(places, std::sync::mpsc::channel().0);
    app.live.switch(&app, false);
    Stage { app, folder }
});

/// Requests as the window sends them, one per line, to a project in which every kind of entity exists.
pub fn requests(data: &[u8]) {
    const PROJECT: &[u8] = include_bytes!("../../crates/desk-core/tests/data/format-2.ailsadesk");
    let app = &STAGE.app;
    let file = STAGE.folder.path().join("case.ailsadesk");
    // The case before writes its last steps to the file first.
    app.finish();
    std::fs::write(&file, PROJECT).expect("room for it");
    app.open_project(&file).expect("the sample can be opened");
    for line in data.split(|b| *b == b'\n').take(40) {
        let Ok(request) = serde_json::from_slice::<Request>(line) else { continue };
        if !is_harmless(&request) {
            continue;
        }
        match handle(app, &request.method, request.params) {
            Ok(Reply::Json(value)) => drop(write_frame(&mut std::io::sink(), &Frame::Json(value))),
            Ok(Reply::Data(head, _)) => assert!(head.is_object()),
            Err(refusal) => assert!(!refusal.text.en.is_empty() && !refusal.text.de.is_empty()),
        }
    }
    app.with_desk(|desk| {
        whole(desk);
        Ok(())
    })
    .expect("an open project");
}
