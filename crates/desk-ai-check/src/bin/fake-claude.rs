//! A stand-in for the program `claude`: speaks its stream of JSON lines, uses the tools of the app through the real bridge,
//! and otherwise does what a script says. The lines are modelled on those of Claude Code 2.1.355.
//!
//! `FAKE_CLAUDE` names the script, a JSON file; `FAKE_CLAUDE_LOG` a file that takes one JSON object per event.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai_check::client::Client;
use serde_json::{Value, json};
use std::io::{BufRead as _, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

fn log(what: &Value) {
    if let Some(path) = std::env::var_os("FAKE_CLAUDE_LOG") {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        writeln!(file, "{what}").unwrap();
    }
}

fn say(line: &Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").unwrap();
    out.flush().unwrap();
}

struct Session {
    model: String,
    tools: Client,
    names: Vec<String>,
    script: Value,
    input: Receiver<Value>,
    /// Messages of the user not yet dealt with: id and text.
    waiting: Vec<(String, String)>,
    /// Ids of the messages this turn deals with.
    turn: Vec<String>,
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let script: Value = std::env::var_os("FAKE_CLAUDE")
        .map(|p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap())
        .unwrap_or_default();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        ["--version"] => {
            println!("{} (Claude Code)", script["version"].as_str().unwrap_or("2.1.355"));
            return ExitCode::SUCCESS;
        }
        ["auth", "status"] => {
            let account = script.get("account").cloned().unwrap_or_else(
                || json!({ "loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max", "email": "ada@example.org" }),
            );
            println!("{account:#}");
            return if account["loggedIn"] == true { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        _ => {}
    }
    let value = |name: &str| arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1)).cloned();
    let read = |name: &str| value(name).map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_default();
    let ours = |k: &str| k.starts_with("CLAUDE") || k.starts_with("MCP") || k.starts_with("ENABLE");
    log(&json!({
        "arguments": arguments, "system": read("--system-prompt-file"), "settings": read("--settings"),
        "folder": std::env::current_dir().unwrap(),
        "environment": std::env::vars().filter(|(k, _)| ours(k)).collect::<std::collections::BTreeMap<_, _>>(),
    }));
    if let Some(words) = script["dies_at_start"].as_str() {
        eprintln!("{words}");
        return ExitCode::from(3);
    }

    let config: Value = serde_json::from_str(&read("--mcp-config")).unwrap();
    let server = &config["mcpServers"]["ailsa"];
    let program = PathBuf::from(server["command"].as_str().unwrap());
    let list: Vec<&str> = server["args"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let env: Vec<(&str, &str)> =
        server["env"].as_object().unwrap().iter().map(|(k, v)| (k.as_str(), v.as_str().unwrap())).collect();
    let mut tools = Client::start(&program, &list, &env, true);
    tools.name = "claude-code";
    let names = tools.tools();
    log(&json!({ "processes": [std::process::id(), tools.process()] }));

    let (send, input) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(serde_json::from_str(&line).unwrap()).is_err() {
                return;
            }
        }
    });
    let model = value("--model").unwrap();
    let mut session = Session { model, tools, names, script, input, waiting: Vec::new(), turn: Vec::new() };
    let mut turns = session.script["turns"].as_array().cloned().unwrap_or_default().into_iter();
    loop {
        while session.waiting.is_empty() {
            let Ok(message) = session.input.recv() else { return ExitCode::SUCCESS };
            session.take(&message);
        }
        session.turn = session.waiting.drain(..).map(|(id, _)| id).collect();
        let steps = turns.next().unwrap_or_else(|| json!([{ "text": "Done." }]));
        if let Some(code) = session.play(steps.as_array().unwrap()) {
            return ExitCode::from(code);
        }
    }
}

impl Session {
    /// Deals with a line of input; true if the user wants the turn to stop.
    fn take(&mut self, message: &Value) -> bool {
        log(&json!({ "input": message }));
        match message["type"].as_str() {
            Some("user") => {
                let text = message["message"]["content"].as_str().unwrap_or_default();
                self.waiting.push((message["uuid"].as_str().unwrap_or_default().into(), text.into()));
            }
            Some("control_request") => {
                let answer = match message["request"]["subtype"].as_str().unwrap() {
                    "mcp_status" => {
                        let mut names: Vec<&str> = self.names.iter().map(String::as_str).collect();
                        names.extend(self.script["extra_tool"].as_str());
                        let tools: Vec<Value> = names.iter().map(|n| json!({ "name": n })).collect();
                        let status = self.script["server_status"].as_str().unwrap_or("connected");
                        json!({ "mcpServers": [{ "name": "ailsa", "status": status, "tools": tools }] })
                    }
                    "interrupt" => json!({ "still_queued": [] }),
                    _ => json!({ "account": { "email": "ada@example.org" }, "models": [] }),
                };
                say(&json!({ "type": "control_response", "response": {
                    "subtype": "success", "request_id": message["request_id"], "response": answer
                }}));
                return message["request"]["subtype"] == "interrupt";
            }
            _ => {}
        }
        false
    }

    fn piece(&self, event: &Value) {
        say(&json!({ "type": "stream_event", "event": event, "parent_tool_use_id": null }));
    }

    fn message(&self, block: &Value) {
        let model = self.script["model"].as_str().unwrap_or(&self.model);
        let usage = json!({ "input_tokens": 4, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 500,
                            "cache_creation": { "ephemeral_1h_input_tokens": 500, "ephemeral_5m_input_tokens": 0 }, "output_tokens": 1 });
        self.piece(&json!({ "type": "message_start", "message": { "model": model, "usage": usage } }));
        self.piece(&json!({ "type": "content_block_start", "index": 0, "content_block": { "type": block["type"] } }));
        if let Some(text) = block["text"].as_str() {
            for word in text.split_inclusive(' ') {
                self.piece(&json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": word } }));
            }
        }
        say(&json!({ "type": "assistant", "parent_tool_use_id": null, "message": {
            "role": "assistant", "model": model, "content": [block], "stop_reason": null, "usage": usage
        }}));
        self.piece(&json!({ "type": "content_block_stop", "index": 0 }));
        self.piece(&json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 50 } }));
        self.piece(&json!({ "type": "message_stop" }));
    }

    fn result(&self, change: &Value) {
        let mut result = json!({
            "type": "result", "subtype": "success", "is_error": false, "stop_reason": "end_turn", "terminal_reason": "completed",
            "result": "Done.", "num_turns": 1, "total_cost_usd": 0.01, "user_message_uuids": self.turn,
        });
        for (name, value) in change.as_object().into_iter().flatten() {
            result[name] = value.clone();
        }
        say(&result);
    }

    fn aborted(&self, reason: &str) {
        self.result(&json!({ "subtype": "error_during_execution", "is_error": true, "terminal_reason": reason, "result": null }));
    }

    /// Plays a turn; an exit code if the program is to end.
    fn play(&mut self, steps: &[Value]) -> Option<u8> {
        let mut tools: Vec<String> = self.names.iter().map(|n| format!("mcp__ailsa__{n}")).collect();
        tools.extend(self.script["late_tool"].as_str().map(str::to_owned));
        say(&json!({
            "type": "system", "subtype": "init", "model": self.model, "tools": tools, "skills": [], "slash_commands": [],
            "mcp_servers": [{ "name": "ailsa", "status": "connected" }],
            "plugins": [{ "name": "cc-plugin-privacy", "path": "builtin" }], "apiKeySource": "none",
        }));
        for (n, step) in steps.iter().enumerate() {
            if let Some(text) = step["text"].as_str() {
                self.message(&json!({ "type": "text", "text": text }));
            } else if let Some(tool) = step["call"].as_str() {
                let id = format!("toolu_{n}");
                let block = json!({ "type": "tool_use", "id": id, "name": format!("mcp__ailsa__{tool}"), "input": step["input"] });
                // The call and the stream take different ways; `early` lets the call arrive so many milliseconds before.
                let early = step["early"].as_u64();
                if early.is_none() {
                    self.message(&block);
                }
                let asked = self.tools.ask("tools/call", json!({
                    "name": tool, "arguments": step["input"], "_meta": { "progressToken": n, "claudecode/toolUseId": id }
                }));
                if let Some(early) = early {
                    std::thread::sleep(Duration::from_millis(early));
                    self.message(&block);
                }
                let result = loop {
                    if let Some(answer) = self.tools.next(Duration::from_millis(20)).filter(|m| m["id"] == asked) {
                        break answer["result"].clone();
                    }
                    while let Ok(message) = self.input.try_recv() {
                        if self.take(&message) {
                            self.tools.tell("notifications/cancelled", &json!({ "requestId": asked }));
                            self.aborted("aborted_tools");
                            return None;
                        }
                    }
                };
                log(&json!({ "result": result }));
                say(
                    &json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": result["content"] }] } }),
                );
                // What the user wrote meanwhile joins the turn.
                self.turn.extend(self.waiting.drain(..).map(|(id, _)| id));
            } else if let Some(ms) = step["wait_ms"].as_u64() {
                // As if it were thinking, so that somebody who watches has time to act.
                let end = std::time::Instant::now() + Duration::from_millis(ms);
                while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
                    match self.input.recv_timeout(left) {
                        Ok(message) if self.take(&message) => {
                            self.aborted("aborted_streaming");
                            return None;
                        }
                        // The app is gone. Whoever stays keeps its files in use.
                        Err(RecvTimeoutError::Disconnected) => std::process::exit(0),
                        _ => {}
                    }
                }
            } else if step["hang"] == true {
                loop {
                    let message = self.input.recv().unwrap();
                    if self.take(&message) {
                        self.aborted("aborted_streaming");
                        return None;
                    }
                }
            } else if step["deaf"] == true {
                // Neither a request to stop nor the end of the input has an effect.
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            } else if let Some(line) = step.get("line") {
                say(line);
            } else if let Some(code) = step["exit"].as_u64() {
                eprintln!("something broke inside");
                return Some(u8::try_from(code).unwrap());
            } else if let Some(change) = step.get("result") {
                self.result(change);
                return None;
            }
        }
        self.result(&json!({}));
        None
    }
}
