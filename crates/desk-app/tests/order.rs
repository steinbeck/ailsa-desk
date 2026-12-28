//! Whoever gets the answer to a command has already heard of everything that happened before it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_app::wire::{Frame, read_frame};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn frame(message: &Value) -> Vec<u8> {
    let mut body = vec![0u8];
    body.extend(message.to_string().into_bytes());
    let mut bytes = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
    bytes.extend(body);
    bytes
}

#[test]
fn an_answer_never_overtakes_what_happened_before_it() {
    let data = tempfile::tempdir().unwrap();
    let mut core = Command::new(env!("CARGO_BIN_EXE_ailsa-desk-core"))
        .args(["serve", "--data"])
        .arg(data.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = core.stdin.take().unwrap();
    let mut output = std::io::BufReader::new(core.stdout.take().unwrap());
    // The last step committed, and how often the app said whether it is saved. That is the last thing it says before it
    // answers, so it is the first to be overtaken.
    let mut heard = (0u64, 0u64);
    let mut ask = |id: u64, method: &str, params: Value, heard: &mut (u64, u64)| -> Value {
        input.write_all(&frame(&json!({ "id": id, "method": method, "params": params }))).unwrap();
        input.flush().unwrap();
        loop {
            let Some(Frame::Json(message) | Frame::Data(message, _)) = read_frame(&mut output).unwrap() else {
                panic!("the core has ended")
            };
            if message["event"] == "committed" {
                heard.0 = message["entry"]["step"].as_u64().unwrap();
            }
            if message["event"] == "saved" {
                heard.1 += 1;
            }
            if message["id"] == id {
                return message["result"].clone();
            }
        }
    };
    ask(1, "project.new", Value::Null, &mut heard);
    for n in 2..800u64 {
        let before = heard.1;
        let command =
            json!({ "command": { "cmd": "notes.add", "args": { "about": null, "text": format!("note {n}") } } });
        let receipt = ask(n, "run", command, &mut heard);
        assert_eq!(receipt["step"].as_u64(), Some(heard.0), "the answer to {n} came before its step");
        assert!(heard.1 > before, "the answer to {n} came before the news about saving");
    }
    drop(ask);
    drop(input);
    core.wait().unwrap();
}
