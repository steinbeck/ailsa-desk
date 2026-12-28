//! The Claude API, and servers that speak its language.
//!
//! One endpoint is used, `POST /v1/messages` with a stream. The conversation is only ever extended: the service ties the
//! model's thinking to every byte before it, and the cache works on the same condition.

use super::http::{Complaint, Http, Patience, Trouble, busy, is_loopback, usually_passes};
use super::{Gauge, Provider, Readiness, Session, Task, Weight};
use crate::event::CostBasis;
use crate::link::Link;
use crate::prices::{PriceList, Tokens};
use crate::secret::Secret;
use crate::stop::StopCause;
use crate::tools::{Cancel, append};
use crate::transcript::Line;
use async_trait::async_trait;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

const VERSION: &str = "2026-10-21";
const MOST_OUTPUT: u64 = 64_000;
/// Below this an answer is cut off so early that asking makes no sense.
const LEAST_OUTPUT: u64 = 1_024;

/// Who is on the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavour {
    /// The Claude API.
    Claude,
    /// A server that offers the same interface for other models, such as Ollama.
    Compatible,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Name of the connection as the user knows it.
    pub name: String,
    /// Address without `/v1/messages`.
    pub base: String,
    pub flavour: Flavour,
    pub key: Option<Secret>,
    pub patience: Patience,
}

impl Settings {
    pub fn claude(key: Secret) -> Self {
        Self {
            name: "Claude API".into(),
            base: "https://api.anthropic.com".into(),
            flavour: Flavour::Claude,
            key: Some(key),
            patience: Patience::default(),
        }
    }
}

pub struct Anthropic {
    settings: Settings,
}

impl Anthropic {
    pub fn new(settings: Settings) -> Self {
        Self { settings }
    }

    fn http(&self) -> Result<Http, StopCause> {
        let s = &self.settings;
        if s.flavour == Flavour::Claude && s.key.as_ref().is_none_or(Secret::is_empty) {
            return Err(StopCause::NotSignedIn { detail: "no key was entered".into() });
        }
        let key = s.key.clone().filter(|k| !k.is_empty()).map(|k| ("x-api-key", k));
        Http::new(&s.base, &[("anthropic-version", VERSION)], key, s.patience)
    }
}

#[async_trait]
impl Provider for Anthropic {
    fn name(&self) -> String {
        self.settings.name.clone()
    }

    fn knows_price(&self, model: &str) -> bool {
        self.settings.flavour == Flavour::Compatible && is_loopback(&self.settings.base)
            || self.settings.flavour == Flavour::Claude && PriceList::shipped().model(model).is_some()
    }

    fn secrets(&self) -> Vec<Secret> {
        self.settings.key.iter().cloned().collect()
    }

    async fn check(&self) -> Result<Readiness, StopCause> {
        let http = self.http()?;
        let answer = match http.get("/v1/models?limit=1000").await {
            Ok(answer) => answer,
            Err(Trouble::Again(again)) => return Err(again.cause),
            Err(Trouble::Stop(cause)) => return Err(cause),
        };
        let list = answer.map_err(|c| match judge(&c, "", &|s| s.to_owned()) {
            Trouble::Again(again) => again.cause,
            Trouble::Stop(cause) => cause,
        })?;
        let models = list["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_owned));
        Ok(Readiness {
            sign_in: self.settings.key.as_ref().map(|_| "api_key".into()),
            billed: self.settings.flavour == Flavour::Claude,
            models: models.collect(),
            ..Readiness::default()
        })
    }

    async fn open(&self, task: Task, link: Arc<Link>) -> Result<Box<dyn Session>, StopCause> {
        let http = self.http()?;
        let claude = self.settings.flavour == Flavour::Claude;
        let free = !claude && is_loopback(&self.settings.base);
        link.set_basis(if claude {
            CostBasis::Billed
        } else if free {
            CostBasis::Free
        } else {
            CostBasis::Unknown
        });
        let tools: Vec<Value> = link
            .catalogue()
            .iter()
            .map(|(name, t)| json!({ "name": name, "description": t.description, "input_schema": t.input }))
            .collect();
        // Everything before `messages` is written once and never again.
        let mut head = Map::new();
        head.insert("model".into(), task.model.clone().into());
        head.insert("stream".into(), true.into());
        if claude {
            head.insert("thinking".into(), json!({ "type": "adaptive", "display": "summarized" }));
            // Marks the end of the conversation so far; moves on by itself with every request.
            head.insert("cache_control".into(), json!({ "type": "ephemeral" }));
            head.insert(
                "system".into(),
                json!([{ "type": "text", "text": task.system, "cache_control": { "type": "ephemeral" } }]),
            );
        } else {
            head.insert("system".into(), task.system.clone().into());
        }
        if let Some(effort) = &task.effort {
            head.insert("output_config".into(), json!({ "effort": effort }));
        }
        head.insert("tools".into(), tools.into());
        let preface = task.past.preface();
        let mut conversation = Conversation {
            http,
            link,
            model: task.model,
            head,
            history: task.past.history,
            claude,
            free,
            last_prompt: 0,
            gauge: Gauge::default(),
            unsent: Weight::default(),
            preface,
        };
        conversation.weigh_all();
        conversation.mend();
        Ok(Box::new(conversation))
    }
}

struct Conversation {
    http: Http,
    link: Arc<Link>,
    model: String,
    head: Map<String, Value>,
    /// The messages as JSON text. Appended to, never changed.
    history: Vec<String>,
    claude: bool,
    free: bool,
    /// Tokens of the last request and answer: what the cache holds.
    last_prompt: u64,
    gauge: Gauge,
    /// What was added since the last answer.
    unsent: Weight,
    /// Told before the first message if the old conversation cannot be continued.
    preface: Option<String>,
}

/// A finished answer.
struct Answer {
    content: Vec<Value>,
    stop_reason: String,
    stop_details: Value,
}

impl Conversation {
    fn push(&mut self, role: &str, content: Value) {
        self.unsent += Weight::of(&content);
        let raw = json!({ "role": role, "content": content }).to_string();
        self.link.write(Line::Message { raw: raw.clone() });
        self.history.push(raw);
    }

    fn weigh_all(&mut self) {
        self.unsent = Weight::of(&self.head["system"]) + Weight::of(&self.head["tools"]);
        for raw in &self.history {
            self.unsent += serde_json::from_str(raw).map(|m: Value| Weight::of(&m["content"])).unwrap_or_default();
        }
    }

    /// After a crash the last message may contain calls without results. The service insists on one for each.
    fn mend(&mut self) {
        let Some(last) = self.history.last().and_then(|raw| serde_json::from_str::<Value>(raw).ok()) else { return };
        if last["role"] == "user" {
            // The next text has to follow an answer; two user messages in a row are accepted, so nothing to do.
            return;
        }
        let results: Vec<Value> = calls_in(last["content"].as_array().map_or(&[], Vec::as_slice))
            .map(|(id, ..)| {
                json!({
                    "type": "tool_result", "tool_use_id": id, "is_error": true,
                    "content": "The app ended before the result was recorded. It may have taken effect; look at the \
                                project before repeating it."
                })
            })
            .collect();
        if !results.is_empty() {
            self.push("user", results.into());
        }
    }

    fn body(&self, max_tokens: u64) -> String {
        let head = Value::Object(self.head.clone()).to_string();
        let head = head.strip_suffix('}').unwrap_or(&head);
        format!("{head},\"max_tokens\":{max_tokens},\"messages\":[{}]}}", self.history.join(","))
    }

    /// What the next request costs at least: reading what the cache holds and writing what is new.
    fn expected(&self) -> Option<f64> {
        let tokens = Tokens { cache_read: self.last_prompt, cache_write_5m: self.unsent.tokens(), ..Tokens::default() };
        if self.free { Some(0.0) } else { PriceList::shipped().model(&self.model).map(|m| m.cost(&tokens)) }
    }

    async fn ask(&mut self) -> Result<Answer, StopCause> {
        let mut attempt = 1;
        loop {
            let left = self.link.before_request(self.expected()).await?;
            let model = PriceList::shipped().model(&self.model).filter(|_| self.claude);
            let mut most = model.map_or(MOST_OUTPUT, |m| m.max_output.min(MOST_OUTPUT));
            if let (Some(left), Some(model)) = (left, model) {
                // The answer cannot become more expensive than what is left.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let affordable = (left / model.price_for(self.last_prompt).output * 1e6) as u64;
                most = most.min(affordable);
                if most < LEAST_OUTPUT {
                    self.link.stop_with(StopCause::Limit(crate::stop::Limit::Cost));
                    return Err(StopCause::Limit(crate::stop::Limit::Cost));
                }
            }
            let link = self.link.clone();
            link.turn_begins();
            match link.unless_stopped(async { Ok(self.once(most).await) }).await? {
                Ok(answer) => return Ok(answer),
                Err(trouble) => {
                    link.unless_stopped(self.http.again(&link, attempt, trouble)).await?;
                    attempt += 1;
                }
            }
        }
    }

    async fn once(&mut self, max_tokens: u64) -> Result<Answer, Trouble> {
        let body = self.body(max_tokens);
        let mut stream = match self.http.stream("/v1/messages", &body).await? {
            Ok(stream) => stream,
            Err(complaint) => return Err(judge(&complaint, &self.model, &|s| self.link.foreign(s))),
        };
        let mut reading = Reading::new(self.link.clone());
        let result = loop {
            match self.http.next(&mut stream).await {
                Ok(Some(event)) => match reading.take(&event.data) {
                    Ok(true) => break Ok(()),
                    Ok(false) => {}
                    Err(trouble) => break Err(trouble),
                },
                Ok(None) => break Err(self.http.cut_off()),
                Err(trouble) => break Err(trouble),
            }
        };
        // What was used is billed, also for an answer that broke off.
        if reading.tokens != Tokens::default() {
            let cost = if self.free {
                Some(0.0)
            } else {
                PriceList::shipped().model(&self.model).filter(|_| self.claude).map(|m| m.cost(&reading.tokens))
            };
            self.link.used(&reading.tokens, cost);
        }
        match result {
            Ok(()) => {
                let added = std::mem::take(&mut self.unsent);
                let seen = reading.tokens.prompt();
                if !self.claude && self.gauge.is_cut(added, seen) {
                    return Err(StopCause::ContextTooSmall { seen }.into());
                }
                self.last_prompt = seen + reading.tokens.output;
                Ok(reading.finish())
            }
            Err(trouble) => {
                reading.withdraw();
                Err(trouble)
            }
        }
    }

    async fn use_tools(&mut self, content: &[Value]) {
        let mut results = Vec::new();
        for (id, name, input) in calls_in(content) {
            let done = self.link.call(id, name, Ok(input.clone()), Cancel::default(), None).await;
            let mut parts = vec![json!({ "type": "text", "text": or_blank(&done.text) })];
            parts.extend(done.images.iter().map(|png| {
                json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": png.base64() } })
            }));
            let mut result = json!({ "type": "tool_result", "tool_use_id": id, "content": parts });
            if done.is_error {
                result["is_error"] = true.into();
            }
            results.push(result);
        }
        if let Some(said) = self.link.messages() {
            results.push(json!({ "type": "text", "text": format!("The user writes while you work:\n{said}") }));
        }
        self.push("user", results.into());
    }
}

/// The service refuses empty texts.
fn or_blank(text: &str) -> &str {
    if text.trim().is_empty() { "(empty)" } else { text }
}

fn calls_in(content: &[Value]) -> impl Iterator<Item = (&str, &str, &Value)> {
    content
        .iter()
        .filter(|b| b["type"] == "tool_use")
        .filter_map(|b| Some((b["id"].as_str()?, b["name"].as_str()?, &b["input"])))
}

#[async_trait]
impl Session for Conversation {
    async fn turn(&mut self, message: &str) -> Result<(), StopCause> {
        let mut text = self.preface.take().unwrap_or_default();
        append(&mut text, message);
        self.push("user", json!([{ "type": "text", "text": text }]));
        self.gauge.new_turn();
        loop {
            let answer = self.ask().await?;
            match answer.stop_reason.as_str() {
                "tool_use" => {
                    self.push("assistant", answer.content.clone().into());
                    self.use_tools(&answer.content).await;
                    if self.link.is_stopped() {
                        return Err(StopCause::Stopped);
                    }
                }
                "end_turn" | "stop_sequence" => {
                    if !answer.content.is_empty() {
                        self.push("assistant", answer.content.into());
                    }
                    return Ok(());
                }
                // An answer that was declined or cut off does not become part of the conversation, and no tool in it is used.
                "refusal" => {
                    let word = |name: &str| answer.stop_details[name].as_str().map(|s| self.link.foreign(s));
                    return Err(StopCause::Refused { category: word("category"), explanation: word("explanation") });
                }
                "max_tokens" | "model_context_window_exceeded" => return Err(StopCause::TooLong),
                other => {
                    return Err(StopCause::Unexpected(format!(
                        "the model stopped with “{}”",
                        self.link.foreign(other)
                    )));
                }
            }
        }
    }
}

/// An answer while it arrives.
struct Reading {
    link: Arc<Link>,
    blocks: BTreeMap<u64, Block>,
    tokens: Tokens,
    stop_reason: Option<String>,
    stop_details: Value,
}

struct Block {
    value: Value,
    /// Pieces of the input of a tool call.
    input: String,
    part: u64,
}

impl Reading {
    fn new(link: Arc<Link>) -> Self {
        Self { link, blocks: BTreeMap::new(), tokens: Tokens::default(), stop_reason: None, stop_details: Value::Null }
    }

    /// Takes one event; true if the answer is complete.
    fn take(&mut self, data: &str) -> Result<bool, Trouble> {
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            return Err(StopCause::Unexpected("the service sent an event that is not JSON".into()).into());
        };
        let index = event["index"].as_u64().unwrap_or(0);
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                let message = &event["message"];
                self.count(&message["usage"]);
                self.link.check_model(message["model"].as_str().unwrap_or_default())?;
            }
            "content_block_start" => {
                let part = self.link.next_part();
                let value = event["content_block"].clone();
                self.show(&value, part);
                self.blocks.insert(index, Block { value, input: String::new(), part });
            }
            "content_block_delta" => {
                let Some(block) = self.blocks.get_mut(&index) else { return Ok(false) };
                let delta = &event["delta"];
                let piece = |name: &str| delta[name].as_str().unwrap_or_default();
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        extend(&mut block.value, "text", piece("text"));
                        self.link.text(block.part, piece("text"));
                    }
                    "thinking_delta" => {
                        extend(&mut block.value, "thinking", piece("thinking"));
                        self.link.thought(block.part, piece("thinking"));
                    }
                    "signature_delta" => extend(&mut block.value, "signature", piece("signature")),
                    "input_json_delta" => block.input.push_str(piece("partial_json")),
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(block) = self.blocks.get_mut(&index)
                    && block.value["type"] == "tool_use"
                    && !block.input.is_empty()
                {
                    // Kept as text if it is not JSON; the link then tells the model.
                    block.value["input"] =
                        serde_json::from_str(&block.input).unwrap_or_else(|_| Value::String(block.input.clone()));
                }
            }
            "message_delta" => {
                self.count(&event["usage"]);
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    self.stop_reason = Some(reason.to_owned());
                    self.stop_details = event["delta"]["stop_details"].clone();
                }
            }
            "message_stop" => return Ok(true),
            "error" => {
                let kind = event["error"]["type"].as_str().unwrap_or_default();
                let status = match kind {
                    "overloaded_error" => 529,
                    "rate_limit_error" => 429,
                    "api_error" | "timeout_error" => 500,
                    _ => 400,
                };
                let c = Complaint { status, should_retry: None, retry_after: None, body: event };
                return Err(judge(&c, "", &|s| self.link.foreign(s)));
            }
            // `ping`, and whatever else will be invented.
            _ => {}
        }
        Ok(false)
    }

    fn show(&self, block: &Value, part: u64) {
        self.link.text(part, block["text"].as_str().unwrap_or_default());
        self.link.thought(part, block["thinking"].as_str().unwrap_or_default());
    }

    /// The counts of a later event replace those of an earlier one.
    fn count(&mut self, usage: &Value) {
        let set = |to: &mut u64, from: &Value| {
            if let Some(n) = from.as_u64() {
                *to = n;
            }
        };
        set(&mut self.tokens.input, &usage["input_tokens"]);
        set(&mut self.tokens.output, &usage["output_tokens"]);
        set(&mut self.tokens.cache_read, &usage["cache_read_input_tokens"]);
        let created = &usage["cache_creation"];
        if created.is_object() {
            set(&mut self.tokens.cache_write_5m, &created["ephemeral_5m_input_tokens"]);
            set(&mut self.tokens.cache_write_1h, &created["ephemeral_1h_input_tokens"]);
        } else if self.tokens.cache_write_1h == 0 {
            set(&mut self.tokens.cache_write_5m, &usage["cache_creation_input_tokens"]);
        }
    }

    fn withdraw(&self) {
        for block in self.blocks.values() {
            self.link.withdraw(block.part);
        }
    }

    fn finish(self) -> Answer {
        let mut content = Vec::new();
        for block in self.blocks.into_values() {
            self.link.text_done(block.value["text"].as_str().unwrap_or_default());
            self.link.thought_done(block.value["thinking"].as_str().unwrap_or_default());
            // Everything goes back as it came, unknown blocks included; only empty texts are refused by the service.
            if block.value["type"] != "text" || block.value["text"].as_str().is_some_and(|t| !t.is_empty()) {
                content.push(block.value);
            }
        }
        Answer { content, stop_reason: self.stop_reason.unwrap_or_default(), stop_details: self.stop_details }
    }
}

fn extend(value: &mut Value, field: &str, more: &str) {
    if let Some(Value::String(text)) = value.get_mut(field) {
        text.push_str(more);
    } else if !more.is_empty() {
        value[field] = more.into();
    }
}

/// What an error of the service means.
fn judge(c: &Complaint, model: &str, clean: &dyn Fn(&str) -> String) -> Trouble {
    let error = &c.body["error"];
    let kind = error["type"].as_str().unwrap_or_default();
    let said = clean(c.message());
    if error["details"]["error_code"] == "enforced_spend_limit_reached" {
        return StopCause::QuotaUsedUp { resets_at: None }.into();
    }
    match (c.status, kind) {
        (401, _) | (_, "authentication_error") => StopCause::NotSignedIn { detail: said }.into(),
        (402, _) | (_, "billing_error") => StopCause::QuotaUsedUp { resets_at: None }.into(),
        // The service has no type of its own for an empty account and reports a bad request.
        (400, _) if said.contains("credit balance is too low") || said.contains("API usage limits") => {
            StopCause::QuotaUsedUp { resets_at: None }.into()
        }
        (403, _) => StopCause::NotPermitted { detail: said }.into(),
        (404, _) => StopCause::NoSuchModel { model: model.to_owned() }.into(),
        (413, _) => StopCause::TooLong.into(),
        (400, _) if said.contains("prompt is too long") => StopCause::TooLong.into(),
        (429, _) if c.retry_after.is_none() && c.should_retry == Some(false) => {
            StopCause::QuotaUsedUp { resets_at: None }.into()
        }
        (status, _) if c.should_retry.unwrap_or_else(|| usually_passes(status)) => busy(c),
        (status, _) if status >= 500 => StopCause::Unavailable { status: Some(status) }.into(),
        (status, _) => {
            let id = c.body["request_id"].as_str().map(|id| format!(", request {}", clean(id))).unwrap_or_default();
            StopCause::Unexpected(format!("the service refused the request ({status}: {said}{id})")).into()
        }
    }
}
