//! The small program between an MCP client and the running app: `ailsa-desk-core mcp`.
//!
//! A client such as Claude Desktop starts it once and keeps it for days. The app comes and goes meanwhile. While it is
//! not running, the bridge offers one tool that says so, and announces the real ones when the app is there.

use super::server::{Backend, Job, serve};
use super::socket::{address_in, connect};
use super::talk::{Client, FromApp, ToApp, VERSION, line, read};
use super::{ADDRESS_VARIABLE, PASS_VARIABLE};
use crate::tools::{Nature, OnProgress, ToolOutput, ToolSpec};
use async_trait::async_trait;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncWriteExt as _, BufReader};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

const ABSENT: &str = "Ailsa-Desk is not running. Ask the user to start it and to open a project, then try again.";
const STATUS: &str = "ailsa_desk_status";
/// How often the bridge looks whether the app has been started.
const LOOK: Duration = Duration::from_secs(2);

/// Connects standard input and output with the running app until the input ends. `data` is the data folder of the app.
pub fn bridge(data: &Path) -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("ailsa-desk-core mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let word = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let app = App::new(data.to_owned(), word(ADDRESS_VARIABLE), word(PASS_VARIABLE));
    runtime.block_on(async move {
        app.clone().watch();
        serve(Through(app), tokio::io::stdin(), tokio::io::stdout()).await;
    });
    // Reading standard input occupies a thread that cannot be interrupted.
    runtime.shutdown_background();
    ExitCode::SUCCESS
}

struct Through(Arc<App>);

/// The app as seen from the bridge.
struct App {
    data: PathBuf,
    address: Option<String>,
    pass: Option<String>,
    line: tokio::sync::Mutex<Option<Arc<Line>>>,
    /// The client that spoke last; there is one per bridge.
    client: Mutex<Option<Client>>,
    changed: Notify,
}

/// A living connection.
struct Line {
    send: mpsc::Sender<ToApp>,
    waiting: Mutex<HashMap<u64, Waiting>>,
    next: AtomicU64,
    dead: CancellationToken,
}

enum Waiting {
    Tools(oneshot::Sender<Vec<ToolSpec>>),
    Output(oneshot::Sender<ToolOutput>, OnProgress),
}

impl Line {
    fn waiting(&self) -> MutexGuard<'_, HashMap<u64, Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn enter(&self, who: Waiting) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.waiting().insert(id, who);
        id
    }

    fn deliver(&self, message: FromApp) {
        match message {
            FromApp::Tools { id, tools } => {
                if let Some(Waiting::Tools(to)) = self.waiting().remove(&id) {
                    let _ = to.send(tools);
                }
            }
            FromApp::Output { id, output } => {
                if let Some(Waiting::Output(to, _)) = self.waiting().remove(&id) {
                    let _ = to.send(output);
                }
            }
            FromApp::Progress { id, progress } => {
                let tell = match self.waiting().get(&id) {
                    Some(Waiting::Output(_, tell)) => Some(tell.clone()),
                    _ => None,
                };
                if let Some(tell) = tell {
                    tell(progress);
                }
            }
            FromApp::Welcome { .. } | FromApp::Denied { .. } => {}
        }
    }
}

impl App {
    fn new(data: PathBuf, address: Option<String>, pass: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            data,
            address,
            pass,
            line: tokio::sync::Mutex::new(None),
            client: Mutex::new(None),
            changed: Notify::new(),
        })
    }

    fn client(&self) -> MutexGuard<'_, Option<Client>> {
        self.client.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks for the app from time to time and announces that it came or went.
    fn watch(self: Arc<Self>) {
        tokio::spawn(async move {
            let mut was_there = false;
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(client) = self.client().clone() else { continue };
                let is_there = self.reach(&client).await.is_ok();
                if is_there != was_there {
                    was_there = is_there;
                    self.changed.notify_one();
                }
            }
        });
    }

    /// The connection, made if there is none.
    async fn reach(&self, client: &Client) -> Result<Arc<Line>, String> {
        let mut slot = self.line.lock().await;
        if let Some(line) = slot.as_ref().filter(|l| !l.dead.is_cancelled()) {
            return Ok(line.clone());
        }
        *slot = None;
        let address = self.address.clone().or_else(|| address_in(&self.data)).ok_or(ABSENT)?;
        let stream = connect(&address).await.map_err(|_| ABSENT)?;
        let (from, mut to) = tokio::io::split(stream);
        let mut from = BufReader::new(from);
        let hello = ToApp::Hello { version: VERSION, client: client.clone(), pass: self.pass.clone() };
        to.write_all(line(&hello).as_bytes()).await.map_err(|_| ABSENT)?;
        to.flush().await.map_err(|_| ABSENT)?;
        match tokio::time::timeout(Duration::from_secs(10), read::<FromApp>(&mut from)).await {
            Ok(Some(FromApp::Welcome { .. })) => {}
            Ok(Some(FromApp::Denied { why })) => return Err(why),
            _ => return Err(ABSENT.into()),
        }
        let (send, mut outgoing) = mpsc::channel::<ToApp>(64);
        let living = Arc::new(Line {
            send,
            waiting: Mutex::default(),
            next: AtomicU64::new(1),
            dead: CancellationToken::new(),
        });
        let dead = living.dead.clone();
        tokio::spawn(async move {
            while let Some(message) = outgoing.recv().await {
                if to.write_all(line(&message).as_bytes()).await.is_err() || to.flush().await.is_err() {
                    break;
                }
            }
            dead.cancel();
        });
        let reading = living.clone();
        tokio::spawn(async move {
            while let Some(message) = read::<FromApp>(&mut from).await {
                reading.deliver(message);
            }
            reading.dead.cancel();
            // Whoever still waits learns it from the closed channel.
            reading.waiting().clear();
        });
        *slot = Some(living.clone());
        Ok(living)
    }
}

fn status_tool() -> ToolSpec {
    ToolSpec {
        name: STATUS.into(),
        description: format!("{ABSENT} This tool tells whether it is running now; the other tools appear then."),
        input: serde_json::json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        output: None,
        nature: Nature { read_only: true, destructive: false, idempotent: true },
    }
}

#[async_trait]
impl Backend for Through {
    fn instructions(&self) -> String {
        "Ailsa-Desk determines the constitution of organic compounds from NMR data. The tools read and change the project \
         that is open in the app; the user sees every step there. Read the state of the project first. Every decision \
         needs a reason. The user has to agree once in the app before you can use the tools. If only the tool \
         ailsa_desk_status is offered, the app is not running."
            .into()
    }

    async fn list(&self, client: &Client) -> Vec<ToolSpec> {
        *self.0.client() = Some(client.clone());
        let Ok(line) = self.0.reach(client).await else {
            // A run without its app must fail visibly instead of going on with a tool that says nothing.
            return if self.0.pass.is_some() { Vec::new() } else { vec![status_tool()] };
        };
        let (give, take) = oneshot::channel();
        let id = line.enter(Waiting::Tools(give));
        let _ = line.send.send(ToApp::List { id }).await;
        take.await.unwrap_or_default()
    }

    async fn call(&self, client: &Client, job: Job) -> ToolOutput {
        *self.0.client() = Some(client.clone());
        let line = match self.0.reach(client).await {
            Ok(_) if job.tool == STATUS => {
                self.0.changed.notify_one();
                return ToolOutput::text("Ailsa-Desk is running. Its tools are available now.");
            }
            Ok(line) => line,
            Err(why) => return ToolOutput { is_error: job.tool != STATUS, ..ToolOutput::text(why) },
        };
        let (give, take) = oneshot::channel();
        let id = line.enter(Waiting::Output(give, job.on_progress));
        let _ = line.send.send(ToApp::Call { id, tool: job.tool, input: job.input, name: job.name }).await;
        tokio::select! {
            output = take => output.unwrap_or_else(|_| ToolOutput::error(
                "Ailsa-Desk was closed during this call. It may have taken effect."
            )),
            () = job.cancel.0.cancelled() => {
                line.waiting().remove(&id);
                let _ = line.send.send(ToApp::Cancel { id }).await;
                ToolOutput::error("Cancelled.")
            }
        }
    }

    async fn changed(&self) {
        self.0.changed.notified().await;
    }
}
