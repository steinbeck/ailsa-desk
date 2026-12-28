//! A client of the Model Context Protocol, just large enough to use a server like others do.

use serde_json::{Value, json};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

pub struct Client {
    child: Child,
    to: Option<ChildStdin>,
    from: Receiver<Value>,
    /// Messages that came while waiting for something else.
    pub aside: Vec<Value>,
    next: u64,
    /// The generation with a version in each request, or the one with `initialize`.
    pub modern: bool,
    pub name: &'static str,
}

impl Client {
    pub fn start(program: &Path, arguments: &[&str], env: &[(&str, &str)], modern: bool) -> Self {
        let mut child = Command::new(program)
            .args(arguments)
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the server starts");
        let (send, from) = channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let message = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON: {line}"));
                if send.send(message).is_err() {
                    return;
                }
            }
        });
        let to = child.stdin.take();
        Self { child, to, from, aside: Vec::new(), next: 0, modern, name: "Sample Client" }
    }

    pub fn write(&mut self, text: &str) {
        let to = self.to.as_mut().unwrap();
        writeln!(to, "{text}").unwrap();
        to.flush().unwrap();
    }

    /// Sends a request and returns its id.
    pub fn ask(&mut self, method: &str, mut params: Value) -> u64 {
        self.next += 1;
        if self.modern {
            let meta = &mut params["_meta"];
            meta["io.modelcontextprotocol/protocolVersion"] = "2026-07-28".into();
            meta["io.modelcontextprotocol/clientCapabilities"] = json!({});
            meta["io.modelcontextprotocol/clientInfo"] = json!({ "name": self.name, "version": "1" });
        }
        let id = self.next;
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string());
        id
    }

    pub fn tell(&mut self, method: &str, params: &Value) {
        self.write(&json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string());
    }

    pub fn next(&mut self, most: Duration) -> Option<Value> {
        match self.from.recv_timeout(most) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => None,
        }
    }

    /// The answer to a request; everything else is put aside.
    pub fn answer(&mut self, id: u64) -> Value {
        loop {
            let message = self.next(Duration::from_secs(20)).unwrap_or_else(|| panic!("no answer to {id}"));
            if message["id"] == id && message.get("method").is_none() {
                return message;
            }
            self.aside.push(message);
        }
    }

    /// Asks and waits; the result, or the error if there was one.
    pub fn get(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        let id = self.ask(method, params);
        let answer = self.answer(id);
        answer.get("error").map_or_else(|| Ok(answer["result"].clone()), |e| Err(e.clone()))
    }

    pub fn hello(&mut self) -> Value {
        if self.modern {
            return self.get("server/discover", json!({})).unwrap();
        }
        let params = json!({
            "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": self.name, "version": "1" }
        });
        let result = self.get("initialize", params).unwrap();
        self.tell("notifications/initialized", &json!({}));
        result
    }

    pub fn tools(&mut self) -> Vec<String> {
        let list = self.get("tools/list", json!({})).unwrap();
        list["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect()
    }

    pub fn call(&mut self, tool: &str, input: &Value) -> Value {
        self.get("tools/call", json!({ "name": tool, "arguments": input })).unwrap()
    }

    /// Closes the input and waits for the server to end by itself.
    pub fn finish(mut self) -> bool {
        self.to = None;
        for _ in 0..100 {
            if let Ok(Some(status)) = self.child.try_wait() {
                return status.success();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        false
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
