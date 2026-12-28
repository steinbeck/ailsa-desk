//! Throwaway core used by both shells. It never talks to a window toolkit.
//!
//! Framing on stdin and stdout: u32 little-endian payload length, u8 kind, payload.
//! kind 0 = one JSON-RPC 2.0 message, kind 1 = u32 little-endian request id followed by raw bytes.
//! A method that returns bulk data sends the binary frame first and the JSON reply second.
mod bruker;
mod lsd;
mod python;

use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Out(Arc<Mutex<io::Stdout>>);

impl Out {
    fn frame(&self, kind: u8, parts: &[&[u8]]) {
        let len: usize = parts.iter().map(|p| p.len()).sum();
        let mut o = self.0.lock().unwrap();
        let mut head = (len as u32).to_le_bytes().to_vec();
        head.push(kind);
        let ok = o
            .write_all(&head)
            .and_then(|_| parts.iter().try_for_each(|p| o.write_all(p)))
            .and_then(|_| o.flush());
        if ok.is_err() {
            std::process::exit(0); // the shell is gone
        }
    }
    pub fn json(&self, v: &Value) {
        self.frame(0, &[v.to_string().as_bytes()]);
    }
    pub fn notify(&self, method: &str, params: Value) {
        self.json(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }
    pub fn binary(&self, id: u32, bytes: &[u8]) {
        self.frame(1, &[&id.to_le_bytes(), bytes]);
    }
}

fn dispatch(out: &Out, id: u32, method: &str, p: &Value) -> Result<Value, String> {
    let s = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
    match method {
        "core.hello" => Ok(json!({"core": env!("CARGO_PKG_VERSION"), "pid": std::process::id()})),
        "bruker.open2d" => {
            let (meta, bytes) = bruker::open2d(&s("path").ok_or("path missing")?)?;
            out.binary(id, bytes);
            Ok(meta)
        }
        "python.call" => python::call(
            s("python"),
            p.get("values").cloned().unwrap_or(json!([1, 2, 3])),
        ),
        "lsd.run" => lsd::run(
            out,
            s("lsd"),
            s("input"),
            p.get("timeoutMs").and_then(Value::as_u64).unwrap_or(20_000),
        ),
        _ => Err(format!("unknown method {method}")),
    }
}

fn main() {
    let out = Out(Arc::new(Mutex::new(io::stdout())));
    let mut stdin = io::stdin().lock();
    let mut head = [0u8; 5];
    while stdin.read_exact(&mut head).is_ok() {
        let len = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
        if head[4] != 0 || len > 1 << 20 {
            break; // requests are small JSON messages; anything else is a protocol error
        }
        let mut buf = vec![0; len];
        if stdin.read_exact(&mut buf).is_err() {
            break;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };
        let out = out.clone();
        std::thread::spawn(move || {
            let id = msg["id"].as_u64().unwrap_or(0) as u32;
            let r = dispatch(
                &out,
                id,
                msg["method"].as_str().unwrap_or(""),
                &msg["params"],
            );
            out.json(&match r {
                Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
                Err(e) => {
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": e}})
                }
            });
        });
    }
    python::shutdown();
}
