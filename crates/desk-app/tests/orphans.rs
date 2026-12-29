//! When the core is killed it cannot clean up. What it started has to end all the same, and the next start puts away what
//! was left lying around. The real program is started and killed here.
//!
//! Needs LSD (`AILSA_DESK_LSD`).
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stderr)]

use desk_app::wire::{Frame, read_frame, write_frame};
use serde_json::{Value, json};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Core {
    process: Child,
    to: BufWriter<ChildStdin>,
    from: BufReader<ChildStdout>,
    asked: u64,
}

impl Core {
    fn start(data: &Path) -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_ailsa-desk-core"))
            .args(["serve", "--data"])
            .arg(data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (to, from) = (process.stdin.take().unwrap(), process.stdout.take().unwrap());
        Self { process, to: BufWriter::new(to), from: BufReader::new(from), asked: 0 }
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.asked += 1;
        write_frame(&mut self.to, &Frame::Json(json!({ "id": self.asked, "method": method, "params": params })))
            .unwrap();
        loop {
            let (Frame::Json(message) | Frame::Data(message, _)) = read_frame(&mut self.from).unwrap().unwrap();
            if message["id"] == self.asked {
                assert!(message["error"].is_null(), "{method}: {message}");
                return message["result"].clone();
            }
        }
    }

    fn run(&mut self, command: &str, args: Value) {
        self.ask("run", json!({ "command": { "cmd": command, "args": args } }));
    }
}

/// An input that keeps LSD busy for hours and lets it count all the time: 14 carbons and hardly any correlation.
fn endless() -> String {
    let carbons = [
        (0, 2),
        (0, 2),
        (1, 2),
        (0, 2),
        (1, 2),
        (0, 3),
        (0, 3),
        (1, 3),
        (2, 3),
        (2, 3),
        (2, 3),
        (3, 3),
        (3, 3),
        (3, 3),
    ];
    let mut text = String::new();
    for (i, (h, y)) in carbons.iter().enumerate() {
        text += &format!("MULT {} C {y} {h}\n", i + 1);
        if *h > 0 {
            text += &format!("HSQC {0} {0}\n", i + 1);
        }
    }
    text + "MULT 15 O 2 0\nMULT 16 O 3 0\nDUPL 1\nBOND 1 15\nCOSY 3 5\nEXIT\n"
}

/// Every file of this name below a folder.
fn find(folder: &Path, name: &str) -> Vec<PathBuf> {
    let Ok(list) = std::fs::read_dir(folder) else { return Vec::new() };
    list.flatten()
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                find(&path, name)
            } else if entry.file_name() == name {
                vec![path]
            } else {
                Vec::new()
            }
        })
        .collect()
}

/// What LSD has counted so far, as long as there is something.
fn counted(data: &Path) -> Option<u64> {
    let file = find(&data.join("scratch"), "solncounter").pop()?;
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

/// Stops LSD whatever happens, so that a failed test leaves nothing running.
struct Tidy(PathBuf);

impl Drop for Tidy {
    fn drop(&mut self) {
        for file in find(&self.0.join("scratch"), "solncounter") {
            let _ = std::fs::write(file.with_file_name("stoplsd"), "");
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}

/// A core in the middle of a long search.
fn searching(data: &Path) -> Core {
    let mut core = Core::start(data);
    core.ask("project.new", json!({}));
    core.run("search.set_manual_lsd", json!({ "text": endless() }));
    core.run("search.set", json!({ "time_limit_s": 3600, "max_solutions": 200_000 }));
    core.run("search.start", json!({}));
    let begin = Instant::now();
    while counted(data).is_none_or(|n| n < 1000) {
        assert!(begin.elapsed() < Duration::from_secs(60), "LSD does not start to count");
        std::thread::sleep(Duration::from_millis(50));
    }
    core
}

fn lsd() -> bool {
    let there = std::env::var_os("AILSA_DESK_LSD").is_some_and(|p| Path::new(&p).is_file());
    if !there {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "AILSA_DESK_LSD does not name a program");
        eprintln!("skipped: AILSA_DESK_LSD is not set");
    }
    there
}

fn is_counting(data: &Path) -> bool {
    let before = counted(data);
    std::thread::sleep(Duration::from_millis(1500));
    counted(data) != before
}

#[test]
fn an_engine_ends_soon_after_a_core_that_was_killed() {
    if !lsd() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    let _tidy = Tidy(data.clone());
    let mut core = searching(&data);
    assert!(is_counting(&data), "the test sees LSD work");
    core.process.kill().unwrap();
    core.process.wait().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(!is_counting(&data), "LSD still counts five seconds after its core was killed");
}

#[test]
fn an_engine_ends_with_a_core_that_is_closed() {
    if !lsd() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    let _tidy = Tidy(data.clone());
    let Core { mut process, to, from, .. } = searching(&data);
    drop((to, from));
    let begin = Instant::now();
    while process.try_wait().unwrap().is_none() {
        assert!(begin.elapsed() < Duration::from_secs(20), "the core does not end when nobody talks to it any more");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_secs(1));
    assert!(!is_counting(&data), "LSD still counts after its core has ended");
}

#[test]
fn the_next_start_puts_away_what_a_killed_core_left() {
    if !lsd() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    let _tidy = Tidy(data.clone());
    let mut core = searching(&data);
    core.process.kill().unwrap();
    core.process.wait().unwrap();
    let left = || std::fs::read_dir(data.join("scratch")).map_or(0, Iterator::count);
    assert_eq!(left(), 1);
    // A folder of somebody still working stays, and so does what is not ours.
    let mine = data.join("scratch").join(format!("search-{}-0", std::process::id()));
    std::fs::create_dir(&mine).unwrap();
    std::fs::create_dir(data.join("scratch").join("notes")).unwrap();
    let mut next = Core::start(&data);
    next.ask("project.new", json!({}));
    let begin = Instant::now();
    while left() > 2 {
        assert!(begin.elapsed() < Duration::from_secs(15), "the folder of the killed search is still there");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(mine.is_dir() && data.join("scratch").join("notes").is_dir());
    next.process.kill().unwrap();
    next.process.wait().unwrap();
}
