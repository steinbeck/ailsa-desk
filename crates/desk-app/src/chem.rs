//! Client of the chemistry service (Python with RDKit and shiftpred), see `python/PROTOCOL.md`.
//!
//! The service starts in the background and is started again if it dies; it keeps no state.

use leash::Leash;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ChemError {
    #[error("the chemistry service is missing or does not start: {0}")]
    Missing(String),
    #[error("the chemistry service stopped working")]
    Died,
    #[error("the chemistry service took too long")]
    TooSlow,
    #[error("cancelled")]
    Cancelled,
    /// Refused or failed call: stable kind and text for the details.
    #[error("{message}")]
    Call { kind: String, message: String },
}

#[derive(Deserialize)]
struct RuntimeFile {
    executable: String,
    arguments: Vec<String>,
    #[serde(default)]
    version: String,
    #[serde(default)]
    python: String,
    #[serde(default)]
    libraries: BTreeMap<String, String>,
}

/// What to start: the folder of the packed runtime, or any program for development.
#[derive(Debug, Clone)]
pub struct ChemProgram {
    pub executable: PathBuf,
    pub arguments: Vec<String>,
    pub folder: Option<PathBuf>,
    /// Names and versions of what is inside, as far as the runtime says so.
    pub contents: Vec<(String, String)>,
}

impl ChemProgram {
    /// `, runtime 0.1.0, python 3.14.11, rdkit 2026.9.3`, for the diagnostic report.
    pub fn versions(&self) -> String {
        self.contents.iter().map(|(name, version)| format!(", {name} {version}")).collect()
    }

    /// Reads `runtime.json` in the folder of a packed runtime.
    pub fn in_folder(folder: &Path) -> Result<Self, ChemError> {
        let missing = |e: String| ChemError::Missing(e);
        let text = std::fs::read_to_string(folder.join("runtime.json")).map_err(|e| missing(e.to_string()))?;
        let file: RuntimeFile = serde_json::from_str(&text).map_err(|e| missing(e.to_string()))?;
        let own = [("runtime".to_owned(), file.version), ("python".to_owned(), file.python)];
        let contents = own.into_iter().chain(file.libraries).filter(|(_, version)| !version.is_empty()).collect();
        Ok(Self { executable: folder.join(file.executable), arguments: file.arguments, folder: None, contents })
    }
}

type Answer = Result<Value, ChemError>;
/// Receives steps done and, if known, steps in all.
pub type OnProgress = Box<dyn Fn(u64, Option<u64>) + Send>;

struct Waiting {
    answer: Sender<Answer>,
    progress: Option<OnProgress>,
}

struct Running {
    child: Child,
    /// It ends by itself when its input closes, but not in the middle of a long calculation.
    _leash: Leash,
    input: ChildStdin,
}

#[derive(Default)]
struct Shared {
    waiting: Mutex<HashMap<u64, Waiting>>,
    ready: AtomicBool,
}

pub struct Chem {
    program: Option<ChemProgram>,
    running: Mutex<Option<Running>>,
    shared: Arc<Shared>,
    next: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Chem {
    pub fn new(program: Option<ChemProgram>) -> Self {
        Self { program, running: Mutex::new(None), shared: Arc::default(), next: AtomicU64::new(1) }
    }

    /// Starts the service without waiting for it.
    pub fn warm_up(&self) -> Result<(), ChemError> {
        self.start_if_needed(&mut lock(&self.running))
    }

    pub fn is_ready(&self) -> bool {
        self.shared.ready.load(Ordering::Relaxed)
    }

    fn start_if_needed(&self, running: &mut Option<Running>) -> Result<(), ChemError> {
        if let Some(r) = running
            && r.child.try_wait().is_ok_and(|status| status.is_none())
        {
            return Ok(());
        }
        let program = self.program.as_ref().ok_or_else(|| ChemError::Missing("not installed".into()))?;
        self.shared.ready.store(false, Ordering::Relaxed);
        let mut command = Command::new(&program.executable);
        command.args(&program.arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(folder) = &program.folder {
            command.current_dir(folder);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|e| ChemError::Missing(e.to_string()))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(ChemError::Died);
        };
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || listen(BufReader::new(output), &shared));
        let leash = Leash::on(child.id());
        *running = Some(Running { child, _leash: leash, input });
        Ok(())
    }

    /// Calls a method and waits for the answer.
    pub fn call(&self, method: &str, params: Value, limit: Duration) -> Answer {
        self.call_with(method, params, limit, &|| false, None)
    }

    /// Calls a method; `cancelled` is asked about ten times per second.
    pub fn call_with(
        &self,
        method: &str,
        params: Value,
        limit: Duration,
        cancelled: &dyn Fn() -> bool,
        progress: Option<OnProgress>,
    ) -> Answer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, wait): (Sender<Answer>, Receiver<Answer>) = channel();
        lock(&self.shared.waiting).insert(id, Waiting { answer, progress });
        let sent = self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        if let Err(e) = sent {
            lock(&self.shared.waiting).remove(&id);
            return Err(e);
        }
        let started = Instant::now();
        let mut asked_to_cancel = false;
        loop {
            match wait.recv_timeout(Duration::from_millis(100)) {
                Ok(answer) => return answer,
                Err(RecvTimeoutError::Disconnected) => return Err(ChemError::Died),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if !asked_to_cancel && cancelled() {
                asked_to_cancel = true;
                let _ = self.send(&json!({"jsonrpc": "2.0", "method": "$/cancel", "params": {"id": id}}));
            }
            if started.elapsed() > limit {
                // A step inside RDKit cannot be interrupted; only a new process helps.
                self.stop();
                return Err(ChemError::TooSlow);
            }
        }
    }

    fn send(&self, message: &Value) -> Result<(), ChemError> {
        let mut line = message.to_string();
        line.push('\n');
        let mut running = lock(&self.running);
        for _ in 0..2 {
            self.start_if_needed(&mut running)?;
            if let Some(r) = running.as_mut()
                && r.input.write_all(line.as_bytes()).and_then(|()| r.input.flush()).is_ok()
            {
                return Ok(());
            }
            // The pipe is broken: the process is gone or going.
            if let Some(mut r) = running.take() {
                let _ = r.child.kill();
                let _ = r.child.wait();
            }
        }
        Err(ChemError::Died)
    }

    pub fn stop(&self) {
        if let Some(mut r) = lock(&self.running).take() {
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }
}

impl Drop for Chem {
    fn drop(&mut self) {
        self.stop();
    }
}

fn listen(output: impl BufRead, shared: &Shared) {
    for line in output.lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        match message.get("method").and_then(Value::as_str) {
            Some("$/ready") => {
                let fine = message.pointer("/params/state").and_then(Value::as_str) == Some("ready");
                shared.ready.store(fine, Ordering::Relaxed);
            }
            Some("$/progress") => {
                let id = message.pointer("/params/id").and_then(Value::as_u64);
                let done = message.pointer("/params/done").and_then(Value::as_u64).unwrap_or(0);
                let total = message.pointer("/params/total").and_then(Value::as_u64);
                // The report runs without the lock, so that it may call the service itself.
                let report = id.and_then(|id| lock(&shared.waiting).get_mut(&id).and_then(|w| w.progress.take()));
                if let (Some(id), Some(report)) = (id, report) {
                    report(done, total);
                    if let Some(waiting) = lock(&shared.waiting).get_mut(&id) {
                        waiting.progress = Some(report);
                    }
                }
            }
            Some(_) => {}
            None => {
                let Some(id) = message.get("id").and_then(Value::as_u64) else { continue };
                let Some(waiting) = lock(&shared.waiting).remove(&id) else { continue };
                let answer = match message.get("error") {
                    None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
                    Some(error) => {
                        let kind = error.pointer("/data/kind").and_then(Value::as_str).unwrap_or("unknown").to_owned();
                        let text = error.get("message").and_then(Value::as_str).unwrap_or("").to_owned();
                        Err(if kind == "cancelled" {
                            ChemError::Cancelled
                        } else {
                            ChemError::Call { kind, message: text }
                        })
                    }
                };
                let _ = waiting.answer.send(answer);
            }
        }
    }
    // The process ended: nobody will answer the open calls.
    shared.ready.store(false, Ordering::Relaxed);
    for (_, waiting) in lock(&shared.waiting).drain() {
        let _ = waiting.answer.send(Err(ChemError::Died));
    }
}
