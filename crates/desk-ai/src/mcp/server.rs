//! The Model Context Protocol, as far as a server with tools needs it.
//!
//! Two generations are spoken. Since 2026-07-28 every request says which revision it follows, and there is no session;
//! up to 2025-11-25 the client opens with `initialize`. How a client begins decides. Written out instead of taken from a
//! library because it is little: five methods, one line of JSON per message.

use super::talk::{Client, read_line};
use crate::tools::{Cancel, OnProgress, Progress, ToolOutput, ToolSpec};
use async_trait::async_trait;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc;

const MODERN: &str = "2026-07-28";
/// Newest first.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const NO_SUCH_METHOD: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

/// Where the tools are.
#[async_trait]
pub(super) trait Backend: Send + Sync {
    /// What a client should know before it uses the tools.
    fn instructions(&self) -> String;
    async fn list(&self, client: &Client) -> Vec<ToolSpec>;
    async fn call(&self, client: &Client, job: Job) -> ToolOutput;
    /// Resolves when the list of tools has changed.
    async fn changed(&self);
}

pub(super) struct Job {
    /// Name the client gave the call, for the record.
    pub name: Option<String>,
    pub tool: String,
    pub input: Value,
    pub cancel: Cancel,
    pub on_progress: OnProgress,
}

struct Shared<B> {
    backend: B,
    out: mpsc::Sender<Value>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Set by `initialize`: the client and the revision agreed on.
    legacy: Option<(Client, &'static str)>,
    running: HashMap<String, Cancel>,
    /// Requests for news of the list of tools, by id.
    listening: HashMap<String, Value>,
}

/// Serves until the input ends. Calls still running then are cancelled.
pub(super) async fn serve<B: Backend + 'static>(
    backend: B,
    from: impl AsyncRead + Unpin,
    mut to: impl AsyncWrite + Send + Unpin + 'static,
) {
    let (out, mut outgoing) = mpsc::channel::<Value>(64);
    let writer = tokio::spawn(async move {
        while let Some(message) = outgoing.recv().await {
            let line = format!("{message}\n");
            if to.write_all(line.as_bytes()).await.is_err() || to.flush().await.is_err() {
                return;
            }
        }
    });
    let shared = Arc::new(Shared { backend, out, state: Mutex::default() });
    let news = tokio::spawn({
        let shared = shared.clone();
        async move {
            loop {
                shared.backend.changed().await;
                shared.tell_changed().await;
            }
        }
    });
    let mut from = BufReader::new(from);
    while let Ok(Some(line)) = read_line(&mut from).await {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice::<Value>(&line) {
            Ok(message) => shared.clone().take(message).await,
            Err(_) => shared.fail(&Value::Null, PARSE_ERROR, "This is not JSON.", None).await,
        }
    }
    for cancel in shared.state().running.values() {
        cancel.cancel();
    }
    news.abort();
    drop(shared);
    // Answers on their way still go out; whatever hangs is left behind.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), writer).await;
}

/// How a request wants to be answered.
struct Style {
    client: Client,
    /// The revision; `None` for the generation with a version in each request.
    legacy: Option<&'static str>,
}

impl<B: Backend + 'static> Shared<B> {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn send(&self, message: Value) {
        // The client may be gone; the main loop notices that.
        let _ = self.out.send(message).await;
    }

    async fn fail(&self, id: &Value, code: i64, message: &str, data: Option<Value>) {
        let mut error = json!({ "code": code, "message": message });
        if let Some(data) = data {
            error["data"] = data;
        }
        self.send(json!({ "jsonrpc": "2.0", "id": id, "error": error })).await;
    }

    async fn answer(&self, id: &Value, style: &Style, mut result: Map<String, Value>) {
        if style.legacy.is_none() {
            result.insert("resultType".into(), "complete".into());
            result.insert("_meta".into(), json!({ "io.modelcontextprotocol/serverInfo": ourselves() }));
        }
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result })).await;
    }

    async fn take(self: Arc<Self>, message: Value) {
        let Some(method) = message["method"].as_str() else {
            // An answer to something we never ask, or nonsense.
            if message.get("result").is_none() && message.get("error").is_none() {
                self.fail(&message["id"], -32600, "This is not a request.", None).await;
            }
            return;
        };
        let params = &message["params"];
        let id = match message.get("id") {
            Some(id @ (Value::String(_) | Value::Number(_))) => id.clone(),
            Some(_) => return self.fail(&Value::Null, -32600, "The id has to be a text or a number.", None).await,
            None => {
                if method == "notifications/cancelled" {
                    self.cancel(&params["requestId"]);
                }
                return;
            }
        };
        if method == "initialize" {
            return self.initialize(&id, params).await;
        }
        let style = match self.style(params) {
            Ok(style) => style,
            Err((code, text, data)) => return self.fail(&id, code, &text, data).await,
        };
        match method {
            "server/discover" if style.legacy.is_none() => self.discover(&id, &style).await,
            "ping" if style.legacy.is_some() => self.answer(&id, &style, Map::new()).await,
            "tools/list" => {
                // Asking the app may take a moment; the next message must not wait for it.
                tokio::spawn(async move { self.list(&id, &style).await });
            }
            "tools/call" => self.call(id, style, params).await,
            "subscriptions/listen" if style.legacy.is_none() => self.listen(&id, params).await,
            _ => self.fail(&id, NO_SUCH_METHOD, &format!("There is no method “{method}”."), None).await,
        }
    }

    /// Which generation a request belongs to.
    fn style(&self, params: &Value) -> Result<Style, (i64, String, Option<Value>)> {
        let meta = &params["_meta"];
        let supported = || std::iter::once(MODERN).chain(LEGACY).collect::<Vec<_>>();
        match meta["io.modelcontextprotocol/protocolVersion"].as_str() {
            Some(MODERN) => {
                if !meta["io.modelcontextprotocol/clientCapabilities"].is_object() {
                    let text = "`io.modelcontextprotocol/clientCapabilities` is missing in `_meta`.";
                    return Err((INVALID_PARAMS, text.into(), None));
                }
                Ok(Style { client: client(&meta["io.modelcontextprotocol/clientInfo"]), legacy: None })
            }
            Some(asked) => Err((
                UNSUPPORTED_VERSION,
                "Unsupported protocol version".into(),
                Some(json!({ "supported": supported(), "requested": asked })),
            )),
            None => match &self.state().legacy {
                Some((client, version)) => Ok(Style { client: client.clone(), legacy: Some(version) }),
                None => Err((
                    INVALID_PARAMS,
                    format!(
                        "`_meta` does not name the protocol version, and there was no `initialize`. Supported: {}.",
                        supported().join(", ")
                    ),
                    None,
                )),
            },
        }
    }

    async fn initialize(&self, id: &Value, params: &Value) {
        let asked = params["protocolVersion"].as_str().unwrap_or_default();
        // A revision we do not know is answered with the newest one that begins this way.
        let version = LEGACY.into_iter().find(|v| *v == asked).unwrap_or(LEGACY[0]);
        self.state().legacy = Some((client(&params["clientInfo"]), version));
        let result = json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": true } },
            "serverInfo": ourselves(),
            "instructions": self.backend.instructions(),
        });
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result })).await;
    }

    async fn discover(&self, id: &Value, style: &Style) {
        let mut result = Map::new();
        result.insert("supportedVersions".into(), json!([MODERN]));
        result.insert("capabilities".into(), json!({ "tools": { "listChanged": true } }));
        result.insert("instructions".into(), self.backend.instructions().into());
        fresh(&mut result);
        self.answer(id, style, result).await;
    }

    async fn list(&self, id: &Value, style: &Style) {
        let tools: Vec<Value> =
            self.backend.list(&style.client).await.iter().map(|t| describe(t, style.legacy)).collect();
        let mut result = Map::new();
        result.insert("tools".into(), tools.into());
        if style.legacy.is_none() {
            fresh(&mut result);
        }
        self.answer(id, style, result).await;
    }

    async fn call(self: Arc<Self>, id: Value, style: Style, params: &Value) {
        let Some(tool) = params["name"].as_str().map(str::to_owned) else {
            return self.fail(&id, INVALID_PARAMS, "`name` is missing.", None).await;
        };
        let cancel = Cancel::default();
        let key = id.to_string();
        self.state().running.insert(key.clone(), cancel.clone());
        let meta = &params["_meta"];
        let job = Job {
            name: meta["claudecode/toolUseId"].as_str().map(str::to_owned),
            tool,
            input: params.get("arguments").cloned().unwrap_or_else(|| json!({})),
            cancel: cancel.clone(),
            on_progress: self.reporter(meta.get("progressToken").filter(|t| !t.is_null()).cloned(), cancel.clone()),
        };
        tokio::spawn(async move {
            let output = self.backend.call(&style.client, job).await;
            self.state().running.remove(&key);
            // Nothing more may be sent for a request that was cancelled.
            if !cancel.is_cancelled() {
                self.answer(&id, &style, content(&output, style.legacy)).await;
            }
        });
    }

    /// Passes progress on, if the client wants it. The number has to grow every time, whatever the tool says.
    fn reporter(&self, token: Option<Value>, cancel: Cancel) -> OnProgress {
        let Some(token) = token else { return Arc::new(|_| {}) };
        let out = self.out.clone();
        let last = Mutex::new(-1.0f64);
        Arc::new(move |p: Progress| {
            if cancel.is_cancelled() {
                return;
            }
            let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
            let done = if p.done > *last { p.done } else { *last + 0.001 };
            *last = done;
            let mut params = json!({ "progressToken": token, "progress": done });
            // A total below the count would make no sense to the client.
            if let Some(total) = p.total.filter(|t| *t >= done) {
                params["total"] = total.into();
            }
            if !p.text.is_empty() {
                params["message"] = p.text.into();
            }
            let _ = out.try_send(json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": params }));
        })
    }

    fn cancel(&self, id: &Value) {
        let mut state = self.state();
        state.listening.remove(&id.to_string());
        if let Some(cancel) = state.running.remove(&id.to_string()) {
            cancel.cancel();
        }
    }

    async fn listen(&self, id: &Value, params: &Value) {
        let wanted = params["notifications"]["toolsListChanged"] == true;
        if wanted {
            self.state().listening.insert(id.to_string(), id.clone());
        }
        let agreed = if wanted { json!({ "toolsListChanged": true }) } else { json!({}) };
        self.send(json!({
            "jsonrpc": "2.0", "method": "notifications/subscriptions/acknowledged",
            "params": { "_meta": { "io.modelcontextprotocol/subscriptionId": id }, "notifications": agreed },
        }))
        .await;
    }

    async fn tell_changed(&self) {
        let (legacy, listening) = {
            let state = self.state();
            (state.legacy.is_some(), state.listening.values().cloned().collect::<Vec<_>>())
        };
        const METHOD: &str = "notifications/tools/list_changed";
        for id in listening {
            let meta = json!({ "io.modelcontextprotocol/subscriptionId": id });
            self.send(json!({ "jsonrpc": "2.0", "method": METHOD, "params": { "_meta": meta } })).await;
        }
        if legacy {
            self.send(json!({ "jsonrpc": "2.0", "method": METHOD })).await;
        }
    }
}

fn ourselves() -> Value {
    json!({ "name": "ailsa-desk", "title": "Ailsa-Desk", "version": env!("CARGO_PKG_VERSION") })
}

fn client(info: &Value) -> Client {
    let word = |name: &str| info[name].as_str().unwrap_or_default();
    Client::new(word("name"), word("version"))
}

/// The list depends on whether the app is running, so nobody should keep it.
fn fresh(result: &mut Map<String, Value>) {
    result.insert("ttlMs".into(), 0.into());
    result.insert("cacheScope".into(), "private".into());
}

fn describe(tool: &ToolSpec, legacy: Option<&str>) -> Value {
    let mut described = json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.input });
    if legacy.is_none_or(|v| v >= "2025-03-26") {
        described["annotations"] = json!({
            "readOnlyHint": tool.nature.read_only,
            "destructiveHint": tool.nature.destructive,
            "idempotentHint": tool.nature.idempotent,
            // Everything stays in the project.
            "openWorldHint": false,
        });
    }
    if let Some(output) = tool.output.as_ref().filter(|_| legacy.is_none_or(|v| v >= "2025-06-18")) {
        described["outputSchema"] = output.clone();
    }
    // Claude Code would put longer results into a file that the model cannot read.
    described["_meta"] = json!({ "anthropic/maxResultSizeChars": 200_000 });
    described
}

fn content(output: &ToolOutput, legacy: Option<&str>) -> Map<String, Value> {
    let mut parts = Vec::new();
    let text = output.full_text();
    if !text.is_empty() || output.images.is_empty() {
        parts.push(json!({ "type": "text", "text": text }));
    }
    parts.extend(output.images.iter().map(|i| json!({ "type": "image", "mimeType": "image/png", "data": i.base64() })));
    let mut result = Map::new();
    result.insert("content".into(), parts.into());
    if let Some(data) = output.data.as_ref().filter(|_| legacy.is_none_or(|v| v >= "2025-06-18")) {
        // Before 2026-07-28 only objects were allowed.
        if data.is_object() || legacy.is_none() {
            result.insert("structuredContent".into(), data.clone());
        }
    }
    if output.is_error {
        result.insert("isError".into(), true.into());
    }
    result
}
