//! Claude Code as the user has installed it, with the user's own sign-in, as a program beside the app.
//!
//! It is started unmodified with documented switches. It gets our instructions, our tools and nothing else; its tools
//! reach the app through the bridge of [`crate::mcp`]. Signing in is a matter between the user and Claude Code: the app
//! neither offers it nor sees credentials.

mod find;
mod stream;

pub use find::{Account, Launch, NEEDED, Surroundings};

use super::{Provider, Readiness, Session, Task};
use crate::event::CostBasis;
use crate::link::Link;
use crate::mcp::{Front, Pass};
use crate::prices::PriceList;
use crate::stop::StopCause;
use crate::tools::append;
use crate::transcript::Line;
use async_trait::async_trait;
use process_wrap::tokio::ChildWrapper;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use stream::{Reading, SERVER, Step, check_init};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::mpsc;

/// How long the program may take to start and to connect to our tools.
const START: Duration = Duration::from_secs(60);

/// Everything the run must not do or load. See `docs/dev/ai.md` for what each switch is for.
const SWITCHES: [(&str, &str); 15] = [
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_ARTIFACT", "1"),
    ("ENABLE_CLAUDEAI_MCP_SERVERS", "false"),
    ("ENABLE_TOOL_SEARCH", "false"),
    ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1"),
    ("CLAUDE_CODE_DISABLE_REFUSAL_FALLBACK", "1"),
    ("CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK", "1"),
    ("CLAUDE_CODE_STARTUP_FAILURE_RESULTS", "1"),
    ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
    ("CLAUDE_CODE_MAX_RETRIES", "4"),
    ("CLAUDE_CODE_MAX_MCP_DESCRIPTION_LENGTH", "16384"),
    // A paused run waits for as long as the user wants.
    ("MCP_TOOL_TIMEOUT", "604800000"),
    ("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "0"),
    ("MCP_TIMEOUT", "30000"),
];

pub struct Settings {
    /// Path of the program if the user has set one.
    pub program: Option<PathBuf>,
    /// The program of this app that carries our tools to Claude Code, with its arguments: `ailsa-desk-core mcp`.
    pub bridge: (PathBuf, Vec<String>),
    /// Added to the environment; empty except in tests.
    pub extra: Vec<(OsString, OsString)>,
}

pub struct ClaudeCode {
    settings: Settings,
    front: Arc<Front>,
}

impl ClaudeCode {
    pub fn new(settings: Settings, front: Arc<Front>) -> Self {
        Self { settings, front }
    }

    fn launch(&self) -> Result<Launch, StopCause> {
        let program = Surroundings::here().find(self.settings.program.as_deref()).ok_or(StopCause::NotInstalled)?;
        Ok(Launch { program, extra: self.settings.extra.clone() })
    }

    async fn start(
        &self,
        launch: &Launch,
        account: &Account,
        task: &Task,
        link: &Arc<Link>,
        session: &Talk,
    ) -> Result<Conversation, StopCause> {
        let trouble = |what: &str, e: &std::io::Error| StopCause::Unexpected(format!("{what}: {e}"));
        let pass = self.front.pass(link.clone());
        // Instructions and settings go through files: other users can read the command line, and Windows limits it.
        let files = tempfile::Builder::new()
            .prefix("ailsa-desk-run-")
            .tempdir()
            .map_err(|e| trouble("no temporary folder", &e))?;
        let write = |name: &str, content: &str| {
            let path = files.path().join(name);
            std::fs::write(&path, content).map(|()| path).map_err(|e| trouble("no temporary file", &e))
        };
        let (bridge, arguments) = &self.settings.bridge;
        let server = json!({ "mcpServers": { SERVER: {
            "type": "stdio", "command": bridge, "args": arguments, "alwaysLoad": true,
            "env": { crate::mcp::ADDRESS_VARIABLE: self.front.address(), crate::mcp::PASS_VARIABLE: pass.token() },
        }}});
        let settings = json!({
            "disableAllHooks": true, "switchModelsOnFlag": false, "autoMemoryEnabled": false,
            "enableArtifact": false, "disableClaudeAiConnectors": true,
        });
        let system = write("instructions.txt", &task.system)?;
        let server = write("tools.json", &server.to_string())?;
        let settings = write("settings.json", &settings.to_string())?;

        let mut wrap = launch.command(|c| {
            c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
                .args(["--include-partial-messages", "--model", &task.model])
                .args(["--tools", "", "--strict-mcp-config", "--allowedTools", &format!("mcp__{SERVER}__*")])
                .args(["--permission-mode", "dontAsk", "--permission-prompts", "none"])
                .args(["--disable-slash-commands", "--no-chrome", "--setting-sources", account.setting_sources()])
                .arg("--system-prompt-file")
                .arg(system)
                .arg("--mcp-config")
                .arg(server)
                .arg("--settings")
                .arg(settings);
            if let Some(effort) = &task.effort {
                c.args(["--effort", effort]);
            }
            match session {
                Talk::New(id) => c.args(["--session-id", id]),
                Talk::Old(id) => c.args(["--resume", id]),
            };
            c.envs(SWITCHES);
            c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        });
        let mut child = wrap.spawn().map_err(|_| StopCause::NotInstalled)?;
        let (Some(stdin), Some(stdout), Some(mut stderr)) =
            (child.stdin().take(), child.stdout().take(), child.stderr().take())
        else {
            return Err(StopCause::Unexpected("no connection to Claude Code".into()));
        };
        let (send, lines) = mpsc::channel(64);
        tokio::spawn(async move {
            let mut from = BufReader::new(stdout);
            let mut line = Vec::new();
            while from.read_until(b'\n', &mut line).await.is_ok_and(|n| n > 0) {
                if let Ok(message) = serde_json::from_slice::<Value>(&line)
                    && send.send(message).await.is_err()
                {
                    return;
                }
                line.clear();
            }
        });
        let errors = tokio::spawn(async move {
            let mut text = Vec::new();
            let _ = (&mut stderr).take(20_000).read_to_end(&mut text).await;
            // Keep reading, or the program blocks on a full pipe.
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
            String::from_utf8_lossy(&text).into_owned()
        });
        Ok(Conversation {
            child,
            stdin: Some(stdin),
            lines,
            errors: Some(errors),
            reading: Reading::new(link.clone(), task.model.clone()),
            link: link.clone(),
            user_settings: !account.setting_sources().is_empty(),
            open: HashSet::new(),
            asked: 0,
            preface: None,
            _files: files,
            _pass: pass,
        })
    }
}

enum Talk {
    New(String),
    Old(String),
}

#[async_trait]
impl Provider for ClaudeCode {
    fn name(&self) -> String {
        "Claude Code".into()
    }

    fn knows_price(&self, model: &str) -> bool {
        PriceList::shipped().model(model).is_some()
    }

    async fn check(&self) -> Result<Readiness, StopCause> {
        let launch = self.launch()?;
        let version = launch.version().await?;
        Ok(launch.account().await?.readiness(version))
    }

    async fn open(&self, task: Task, link: Arc<Link>) -> Result<Box<dyn Session>, StopCause> {
        let launch = self.launch()?;
        launch.version().await?;
        let account = launch.account().await?;
        link.set_basis(if account.is_plan() { CostBasis::ListPrice } else { CostBasis::Billed });

        if let Some(old) = &task.past.session {
            let mut conversation = self.start(&launch, &account, &task, &link, &Talk::Old(old.clone())).await?;
            match conversation.prepare().await {
                Ok(()) => return Ok(Box::new(conversation)),
                // Claude Code deletes conversations after some weeks. Ours is the record that counts.
                Err(StopCause::Unexpected(why)) if why.contains("No conversation found") => {}
                Err(cause) => {
                    conversation.close().await;
                    return Err(cause);
                }
            }
            conversation.close().await;
        }
        let id = uuid::Uuid::new_v4().to_string();
        let mut conversation = self.start(&launch, &account, &task, &link, &Talk::New(id.clone())).await?;
        if let Err(cause) = conversation.prepare().await {
            conversation.close().await;
            return Err(cause);
        }
        link.write(Line::Session { id });
        if !task.past.lines.is_empty() {
            conversation.preface = Some(task.past.retell());
        }
        Ok(Box::new(conversation))
    }
}

struct Conversation {
    child: Box<dyn ChildWrapper>,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Value>,
    errors: Option<tokio::task::JoinHandle<String>>,
    reading: Reading,
    link: Arc<Link>,
    user_settings: bool,
    /// Our messages that no finished turn has dealt with.
    open: HashSet<String>,
    asked: u64,
    /// Told before the first message if the old conversation is lost.
    preface: Option<String>,
    _files: tempfile::TempDir,
    _pass: Pass,
}

impl Conversation {
    async fn send(&mut self, message: &Value) -> Result<(), StopCause> {
        let mut line = message.to_string();
        line.push('\n');
        let sent = match &mut self.stdin {
            Some(stdin) => stdin.write_all(line.as_bytes()).await.is_ok() && stdin.flush().await.is_ok(),
            None => false,
        };
        if sent { Ok(()) } else { Err(self.died().await) }
    }

    async fn say(&mut self, text: &str) -> Result<(), StopCause> {
        let id = uuid::Uuid::new_v4().to_string();
        self.open.insert(id.clone());
        self.send(&json!({
            "type": "user", "uuid": id, "parent_tool_use_id": null,
            "message": { "role": "user", "content": text },
        }))
        .await
    }

    /// The program is gone without a word on standard output.
    async fn died(&mut self) -> StopCause {
        self.stdin = None;
        let said = match self.errors.take() {
            Some(errors) => tokio::time::timeout(Duration::from_secs(5), errors).await.ok().and_then(Result::ok),
            None => None,
        };
        let said = said.unwrap_or_default();
        let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no message");
        StopCause::Unexpected(format!("Claude Code ended: {}", self.link.foreign(last)))
    }

    /// Asks the program something and waits for the answer. Turns that end meanwhile are errors at the start.
    async fn ask(&mut self, what: Value) -> Result<Value, StopCause> {
        self.asked += 1;
        let ours = format!("ailsa-{}", self.asked);
        self.send(&json!({ "type": "control_request", "request_id": ours, "request": what })).await?;
        loop {
            let Some(line) = self.lines.recv().await else { return Err(self.died().await) };
            match self.reading.take(&line) {
                Step::Control { id, answer } if id == ours => {
                    return answer
                        .map_err(|e| StopCause::Unexpected(format!("Claude Code: {}", self.link.foreign(&e))));
                }
                Step::Ended { how: Err(cause), .. } => return Err(cause),
                Step::Asked { id } => self.refuse(&id).await?,
                _ => {}
            }
        }
    }

    async fn refuse(&mut self, id: &str) -> Result<(), StopCause> {
        self.send(&json!({ "type": "control_response", "response": {
            "subtype": "error", "request_id": id, "error": "nobody can answer this here"
        }}))
        .await
    }

    /// Before anything is sent: are our tools connected, and only ours?
    async fn prepare(&mut self) -> Result<(), StopCause> {
        let work = async {
            self.ask(json!({ "subtype": "initialize" })).await?;
            loop {
                let status = self.ask(json!({ "subtype": "mcp_status" })).await?;
                let servers = status["mcpServers"].as_array().cloned().unwrap_or_default();
                let isolated = |what: String| StopCause::NotIsolated { what };
                if let Some(other) = servers.iter().find(|s| s["name"] != SERVER) {
                    return Err(isolated(format!("the server {} is not ours", other["name"])));
                }
                match servers.first().map(|s| s["status"].as_str().unwrap_or_default()) {
                    Some("connected") => {
                        let mut have: Vec<&str> = servers[0]["tools"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|t| t["name"].as_str())
                            .collect();
                        have.sort_unstable();
                        let want = self.link.catalogue().names();
                        if have != want {
                            return Err(isolated(format!("{} of {} tools arrived", have.len(), want.len())));
                        }
                        return Ok(());
                    }
                    Some("pending") => tokio::time::sleep(Duration::from_millis(100)).await,
                    Some(status) => return Err(isolated(format!("our tools: {}", self.link.foreign(status)))),
                    None => return Err(isolated("our tools are missing".into())),
                }
            }
        };
        tokio::time::timeout(START, work)
            .await
            .unwrap_or_else(|_| Err(StopCause::Unexpected("Claude Code does not start within a minute".into())))
    }

    /// Ends the turn under way and waits until the program says so.
    async fn interrupt(&mut self) {
        let request = json!({ "type": "control_request", "request_id": "stop", "request": { "subtype": "interrupt" } });
        if self.send(&request).await.is_err() {
            return;
        }
        let until_ended = async {
            while let Some(line) = self.lines.recv().await {
                if matches!(self.reading.take(&line), Step::Ended { .. }) {
                    return;
                }
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(10), until_ended).await;
    }
}

enum Next {
    Line(Option<Value>),
    Message(String),
    Stop,
}

#[async_trait]
impl Session for Conversation {
    async fn turn(&mut self, message: &str) -> Result<(), StopCause> {
        let mut text = self.preface.take().unwrap_or_default();
        append(&mut text, message);
        self.link.before_request(None).await?;
        self.say(&text).await?;
        loop {
            let next = tokio::select! {
                biased;
                () = self.link.stopped() => Next::Stop,
                line = self.lines.recv() => Next::Line(line),
                text = self.link.next_message() => Next::Message(text),
            };
            match next {
                Next::Stop => {
                    self.interrupt().await;
                    return Err(StopCause::Stopped);
                }
                // Claude Code passes it on after the tool that is running, or begins another turn with it.
                Next::Message(text) => self.say(&text).await?,
                Next::Line(None) => return Err(self.died().await),
                Next::Line(Some(line)) => match self.reading.take(&line) {
                    Step::Init(init) => {
                        if let Err(what) = check_init(&init, &self.link.catalogue().names(), self.user_settings) {
                            return Err(StopCause::NotIsolated { what });
                        }
                    }
                    Step::Ended { how, messages } => {
                        how?;
                        for id in messages {
                            self.open.remove(&id);
                        }
                        if self.open.is_empty() {
                            return Ok(());
                        }
                    }
                    Step::Asked { id } => self.refuse(&id).await?,
                    Step::Control { .. } | Step::Nothing => {}
                },
            }
        }
    }

    async fn close(&mut self) {
        // With the end of its input the program finishes by itself, and with it the bridge.
        self.stdin = None;
        if tokio::time::timeout(Duration::from_secs(5), self.child.wait()).await.is_err() {
            let _ = self.child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(5), self.child.wait()).await;
        }
    }
}
