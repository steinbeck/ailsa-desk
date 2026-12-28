//! Client for the Rust core: length-prefixed frames over stdio, see spikes/core/src/main.rs.
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
    mpsc,
};

type Answer = Result<(Value, Vec<u8>), String>;

pub struct Core {
    stdin: Mutex<ChildStdin>,
    next: AtomicU32,
    waiting: Arc<Mutex<HashMap<u32, mpsc::Sender<Answer>>>>,
}

impl Core {
    pub fn start(
        exe: &std::path::Path,
        notify: impl Fn(&str, &Value) + Send + 'static,
    ) -> Result<Self, String> {
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", exe.display()))?;
        let (stdin, mut out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let waiting: Arc<Mutex<HashMap<u32, mpsc::Sender<Answer>>>> = Default::default();
        let w = waiting.clone();
        std::thread::spawn(move || {
            let (mut head, mut blobs) = ([0u8; 5], HashMap::new());
            while out.read_exact(&mut head).is_ok() {
                let mut body = vec![0; u32::from_le_bytes(head[..4].try_into().unwrap()) as usize];
                if out.read_exact(&mut body).is_err() {
                    break;
                }
                if head[4] == 1 {
                    blobs.insert(
                        u32::from_le_bytes(body[..4].try_into().unwrap()),
                        body.split_off(4),
                    );
                    continue;
                }
                let Ok(m) = serde_json::from_slice::<Value>(&body) else {
                    continue;
                };
                match m["id"].as_u64() {
                    None => notify(m["method"].as_str().unwrap_or(""), &m["params"]),
                    Some(id) => {
                        let blob = blobs.remove(&(id as u32)).unwrap_or_default();
                        if let Some(tx) = w.lock().unwrap().remove(&(id as u32)) {
                            let _ = tx.send(match m.get("error") {
                                Some(e) => Err(e["message"].as_str().unwrap_or("error").to_owned()),
                                None => Ok((m["result"].clone(), blob)),
                            });
                        }
                    }
                }
            }
            w.lock().unwrap().clear();
            let _ = child.wait();
        });
        Ok(Self {
            stdin: Mutex::new(stdin),
            next: AtomicU32::new(1),
            waiting,
        })
    }

    pub fn call(&self, method: &str, params: Value) -> Answer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.waiting.lock().unwrap().insert(id, tx);
        let b = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
        let mut frame = (b.len() as u32).to_le_bytes().to_vec();
        frame.push(0);
        frame.extend_from_slice(b.as_bytes());
        self.stdin
            .lock()
            .unwrap()
            .write_all(&frame)
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|_| "the core ended".to_owned())?
    }
}
