//! Services with the chat interface of OpenAI: OpenAI itself, OpenRouter, and servers on one's own computer.
//!
//! The interface is spoken in many dialects. The request uses only what all of them know; the answer is read
//! generously. What differs is in the [`Profile`].

use super::http::{Again, Complaint, Http, Patience, Trouble, busy, is_loopback, usually_passes};
use super::{Gauge, Provider, Readiness, Session, Task, Weight};
use crate::event::CostBasis;
use crate::link::Link;
use crate::prices::{Price, Tokens};
use crate::secret::Secret;
use crate::stop::{Limit, StopCause};
use crate::tools::{Cancel, Png, append};
use crate::transcript::Line;
use async_trait::async_trait;
use desk_core::text;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::Duration;

const MOST_OUTPUT: u64 = 32_000;
/// How often in a row a model may fail to form a tool call before the run ends.
const MOST_MISTAKES: u32 = 3;

/// Ollama also offers models that run on the computers of its maker. The program on this computer passes everything on to
/// them; only the name of the model tells: `gemma4:cloud`, `gpt-oss:120b-cloud`.
pub fn is_passed_on(ollama_model: &str) -> bool {
    let tag = ollama_model.trim().rsplit(':').next().unwrap_or_default().to_ascii_lowercase();
    tag == "cloud" || tag.ends_with("-cloud")
}

/// Which dialect is spoken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    OpenAi,
    OpenRouter,
    Ollama,
    LmStudio,
    Vllm,
    /// Any other address.
    Other,
}

impl Profile {
    /// The usual address, if there is one.
    pub fn address(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::OpenRouter => Some("https://openrouter.ai/api/v1"),
            Self::Ollama => Some("http://localhost:11434/v1"),
            Self::LmStudio => Some("http://localhost:1234/v1"),
            Self::Vllm => Some("http://localhost:8000/v1"),
            Self::Other => None,
        }
    }

    /// A model that has to be loaded and works on a graphics card or processor of the user may be silent for long.
    fn patience(self) -> Patience {
        match self {
            Self::OpenAi | Self::OpenRouter => Patience::default(),
            _ => Patience { silence: Duration::from_secs(1800), ..Patience::default() },
        }
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub name: String,
    pub profile: Profile,
    /// Address up to and including `/v1`.
    pub base: String,
    pub key: Option<Secret>,
    /// As entered by the user, for services that do not report the cost.
    pub price: Option<Price>,
    /// Whether the model understands pictures, as found by [`OpenAi::probe`].
    pub images: bool,
    pub patience: Patience,
}

impl Settings {
    pub fn new(profile: Profile, base: Option<String>, key: Option<Secret>) -> Self {
        let name = match profile {
            Profile::OpenAi => "OpenAI",
            Profile::OpenRouter => "OpenRouter",
            Profile::Ollama => "Ollama",
            Profile::LmStudio => "LM Studio",
            Profile::Vllm => "vLLM",
            Profile::Other => "Other service",
        };
        Self {
            name: name.into(),
            profile,
            base: base.or_else(|| profile.address().map(str::to_owned)).unwrap_or_default(),
            key,
            price: None,
            images: true,
            patience: profile.patience(),
        }
    }
}

/// What a model can do, found out with two small requests that contain nothing of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abilities {
    /// Without tools no run is possible.
    pub tools: bool,
    pub images: bool,
}

pub struct OpenAi {
    settings: Settings,
}

impl OpenAi {
    pub fn new(settings: Settings) -> Self {
        Self { settings }
    }

    fn http(&self) -> Result<Http, StopCause> {
        let s = &self.settings;
        let key = s.key.clone().filter(|k| !k.is_empty());
        if key.is_none() && matches!(s.profile, Profile::OpenAi | Profile::OpenRouter) {
            return Err(StopCause::NotSignedIn { detail: "no key was entered".into() });
        }
        let headers: &[(&str, &str)] =
            if s.profile == Profile::OpenRouter { &[("x-title", "Ailsa-Desk")] } else { &[] };
        Http::new(&s.base, headers, key.map(|k| ("authorization", k)), s.patience)
    }

    fn is_free(&self, model: &str) -> bool {
        // Any other program on this computer may pass the question on to a service that charges for it.
        let runs_models = match self.settings.profile {
            Profile::Ollama => !is_passed_on(model),
            Profile::LmStudio | Profile::Vllm => true,
            Profile::OpenAi | Profile::OpenRouter | Profile::Other => false,
        };
        self.settings.price.is_none() && runs_models && is_loopback(&self.settings.base)
    }

    fn head(&self, model: &str, effort: Option<&str>) -> Map<String, Value> {
        let mut head = Map::new();
        head.insert("model".into(), model.into());
        if self.settings.profile == Profile::OpenRouter {
            // Otherwise the request may go to a maker that ignores the tools, or silently to another one.
            head.insert("provider".into(), json!({ "require_parameters": true, "allow_fallbacks": false }));
            head.insert("usage".into(), json!({ "include": true }));
        }
        if let Some(effort) = effort {
            head.insert("reasoning_effort".into(), effort.into());
        }
        head
    }

    /// OpenAI has replaced the usual name of the limit; its newer models refuse the old one.
    fn limit_name(&self) -> &'static str {
        if self.settings.profile == Profile::OpenAi { "max_completion_tokens" } else { "max_tokens" }
    }

    /// Finds out whether a model calls tools and sees pictures. Costs two very small requests.
    pub async fn probe(&self, model: &str) -> Result<Abilities, StopCause> {
        let http = self.http()?;
        let ask = async |content: Value, tools: Option<Value>| {
            let mut body = self.head(model, None);
            body.insert(self.limit_name().into(), 2000.into());
            body.insert("messages".into(), json!([{ "role": "user", "content": content }]));
            if let Some(tools) = tools {
                body.insert("tools".into(), tools);
            }
            http.post("/chat/completions", Value::Object(body).to_string()).await
        };
        let tool = json!([{ "type": "function", "function": {
            "name": "report_word", "description": "Reports a word.",
            "parameters": { "type": "object", "properties": { "word": { "type": "string" } }, "required": ["word"] }
        }}]);
        let first =
            ask("Call the tool report_word with the word “ready”. Do not write anything else.".into(), Some(tool));
        let tools = match first.await {
            Ok(Ok(answer)) => {
                let call = &answer["choices"][0]["message"]["tool_calls"][0]["function"];
                let input = call["arguments"].as_str().and_then(|a| serde_json::from_str::<Value>(a).ok());
                call["name"] == "report_word" && input.is_some_and(|i| i["word"].is_string())
            }
            // Servers say in their own words that a model has no tools; everything else is a real problem.
            Ok(Err(c)) if c.status == 400 && c.message().to_lowercase().contains("tool") => false,
            Ok(Err(c)) => return Err(end_of(judge(&c, model, &|s| self.clean(s)))),
            Err(trouble) => return Err(end_of(trouble)),
        };
        let picture = json!([
            { "type": "text", "text": "Which colour fills this picture? Answer with one English word." },
            image_part(&Png(red_square()))
        ]);
        let images = match ask(picture, None).await {
            Ok(Ok(answer)) => answer["choices"][0]["message"]["content"]
                .as_str()
                .is_some_and(|t| t.to_lowercase().contains("red") || t.to_lowercase().contains("crimson")),
            _ => false,
        };
        Ok(Abilities { tools, images })
    }

    fn clean(&self, text: &str) -> String {
        crate::secret::Scrubber::new(self.secrets()).clean(text)
    }
}

fn end_of(trouble: Trouble) -> StopCause {
    match trouble {
        Trouble::Again(again) => again.cause,
        Trouble::Stop(cause) => cause,
    }
}

fn image_part(png: &Png) -> Value {
    json!({ "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", png.base64()) } })
}

/// A red picture of 64 by 64 points for the probe.
fn red_square() -> Vec<u8> {
    include_bytes!("../../data/red.png").to_vec()
}

#[async_trait]
impl Provider for OpenAi {
    fn name(&self) -> String {
        self.settings.name.clone()
    }

    fn knows_price(&self, model: &str) -> bool {
        self.settings.price.is_some() || self.is_free(model) || self.settings.profile == Profile::OpenRouter
    }

    fn secrets(&self) -> Vec<Secret> {
        self.settings.key.iter().cloned().collect()
    }

    async fn check(&self) -> Result<Readiness, StopCause> {
        let list = self
            .http()?
            .get("/models")
            .await
            .map_err(end_of)?
            .map_err(|c| end_of(judge(&c, "", &|s| self.clean(s))))?;
        let models = list["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_owned));
        Ok(Readiness {
            sign_in: self.settings.key.as_ref().map(|_| "api_key".into()),
            billed: !self.is_free(""),
            models: models.collect(),
            ..Readiness::default()
        })
    }

    async fn open(&self, task: Task, link: Arc<Link>) -> Result<Box<dyn Session>, StopCause> {
        let http = self.http()?;
        link.set_basis(match (self.is_free(&task.model), self.knows_price(&task.model)) {
            (true, _) => CostBasis::Free,
            (false, true) => CostBasis::Billed,
            (false, false) => CostBasis::Unknown,
        });
        let tools: Vec<Value> = link
            .catalogue()
            .iter()
            .map(|(name, t)| {
                json!({ "type": "function", "function": {
                    "name": name, "description": t.description, "parameters": t.input
                }})
            })
            .collect();
        let mut head = self.head(&task.model, task.effort.as_deref());
        head.insert("stream".into(), true.into());
        head.insert("stream_options".into(), json!({ "include_usage": true }));
        head.insert("tools".into(), tools.into());
        let preface = task.past.preface();
        let mut conversation = Conversation {
            http,
            link,
            model: task.model.clone(),
            free: self.is_free(&task.model),
            settings: self.settings.clone(),
            limit_name: self.limit_name(),
            head,
            history: task.past.history,
            last_prompt: 0,
            gauge: Gauge::default(),
            unsent: Weight::default(),
            mistakes: 0,
            preface,
        };
        conversation.unsent = Weight::of(&conversation.head["tools"]);
        if conversation.history.is_empty() {
            conversation.push(json!({ "role": "system", "content": task.system }));
        } else {
            for raw in &conversation.history {
                conversation.unsent += serde_json::from_str(raw).map(|m: Value| Weight::of(&m)).unwrap_or_default();
            }
            conversation.mend();
        }
        Ok(Box::new(conversation))
    }
}

struct Conversation {
    http: Http,
    link: Arc<Link>,
    settings: Settings,
    model: String,
    free: bool,
    limit_name: &'static str,
    head: Map<String, Value>,
    history: Vec<String>,
    last_prompt: u64,
    gauge: Gauge,
    unsent: Weight,
    mistakes: u32,
    /// Told before the first message if the old conversation cannot be continued.
    preface: Option<String>,
}

#[derive(Default)]
struct Answer {
    text: String,
    calls: Vec<CallPieces>,
    finish: String,
    refusal: String,
}

#[derive(Default, Clone)]
struct CallPieces {
    index: Option<u64>,
    id: String,
    name: String,
    arguments: String,
}

impl Conversation {
    fn push(&mut self, message: Value) {
        self.unsent += Weight::of(&message);
        let raw = message.to_string();
        self.link.write(Line::Message { raw: raw.clone() });
        self.history.push(raw);
    }

    /// After a crash there may be calls without results; every one needs a result.
    fn mend(&mut self) {
        let messages: Vec<Value> = self.history.iter().filter_map(|raw| serde_json::from_str(raw).ok()).collect();
        let Some(at) = messages.iter().rposition(|m| m["role"] == "assistant") else { return };
        let answered: Vec<&str> = messages[at..].iter().filter_map(|m| m["tool_call_id"].as_str()).collect();
        let open: Vec<String> = messages[at]["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["id"].as_str())
            .filter(|id| !answered.contains(id))
            .map(str::to_owned)
            .collect();
        for id in open {
            self.push(json!({
                "role": "tool", "tool_call_id": id,
                "content": "The app ended before the result was recorded. It may have taken effect; look at the project \
                            before repeating it."
            }));
        }
    }

    fn body(&self, most: u64) -> String {
        let head = Value::Object(self.head.clone()).to_string();
        let head = head.strip_suffix('}').unwrap_or(&head);
        format!("{head},\"{}\":{most},\"messages\":[{}]}}", self.limit_name, self.history.join(","))
    }

    fn expected(&self) -> Option<f64> {
        let price = self.settings.price?;
        Some(price.cost(&Tokens { input: self.last_prompt + self.unsent.tokens(), ..Tokens::default() }))
    }

    async fn ask(&mut self) -> Result<Answer, StopCause> {
        let mut attempt = 1;
        loop {
            let left = self.link.before_request(self.expected()).await?;
            let mut most = MOST_OUTPUT;
            if let (Some(left), Some(price)) = (left, self.settings.price)
                && price.output > 0.0
            {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let affordable = (left / price.output * 1e6) as u64;
                most = most.min(affordable);
                if most < 256 {
                    self.link.stop_with(StopCause::Limit(Limit::Cost));
                    return Err(StopCause::Limit(Limit::Cost));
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

    async fn once(&mut self, most: u64) -> Result<Answer, Trouble> {
        let body = self.body(most);
        let mut stream = match self.http.stream("/chat/completions", &body).await? {
            Ok(stream) => stream,
            Err(complaint) => return Err(judge(&complaint, &self.model, &|s| self.link.foreign(s))),
        };
        let mut answer = Answer::default();
        let mut usage = Value::Null;
        let (text_part, thought_part) = (self.link.next_part(), self.link.next_part());
        let mut thought = String::new();
        let mut checked = false;
        let result = loop {
            let event = match self.http.next(&mut stream).await {
                Ok(Some(event)) => event,
                // Some servers just close the connection when they are done.
                Ok(None) if !answer.finish.is_empty() => break Ok(()),
                Ok(None) => break Err(self.http.cut_off()),
                Err(trouble) => break Err(trouble),
            };
            if event.data.trim() == "[DONE]" {
                break Ok(());
            }
            let Ok(chunk) = serde_json::from_str::<Value>(&event.data) else {
                break Err(StopCause::Unexpected("the service sent an event that is not JSON".into()).into());
            };
            let choice = &chunk["choices"][0];
            if let Some(error) = [&chunk["error"], &choice["error"]].into_iter().find(|e| !e.is_null()) {
                let status = error["code"].as_u64().and_then(|c| u16::try_from(c).ok()).unwrap_or(500);
                let c = Complaint { status, should_retry: None, retry_after: None, body: json!({ "error": error }) };
                break Err(judge(&c, &self.model, &|s| self.link.foreign(s)));
            }
            if !checked && let Some(model) = chunk["model"].as_str().filter(|m| !m.is_empty()) {
                checked = true;
                if let Err(cause) = self.link.check_model(model) {
                    break Err(cause.into());
                }
            }
            if chunk["usage"].is_object() {
                usage = chunk["usage"].clone();
            }
            let delta = &choice["delta"];
            if let Some(more) = delta["content"].as_str() {
                answer.text.push_str(more);
                self.link.text(text_part, more);
            }
            if let Some(more) = delta["reasoning_content"].as_str().or_else(|| delta["reasoning"].as_str()) {
                thought.push_str(more);
                self.link.thought(thought_part, more);
            }
            if let Some(more) = delta["refusal"].as_str() {
                answer.refusal.push_str(more);
            }
            for piece in delta["tool_calls"].as_array().into_iter().flatten() {
                collect(&mut answer.calls, piece);
            }
            if let Some(finish) = choice["finish_reason"].as_str() {
                finish.clone_into(&mut answer.finish);
            }
        };
        let tokens = count(&usage);
        if usage.is_object() || result.is_ok() {
            let cost = if self.free {
                Some(0.0)
            } else {
                self.settings.price.map(|p| p.cost(&tokens)).or_else(|| usage["cost"].as_f64())
            };
            self.link.used(&tokens, cost);
        }
        if let Err(trouble) = result {
            self.link.withdraw(text_part);
            self.link.withdraw(thought_part);
            return Err(trouble);
        }
        if answer.finish == "error" {
            self.link.withdraw(text_part);
            let c = Complaint { status: 500, should_retry: None, retry_after: None, body: Value::Null };
            return Err(busy(&c));
        }
        self.link.thought_done(&thought);
        self.link.text_done(&answer.text);
        let added = std::mem::take(&mut self.unsent);
        if self.gauge.is_cut(added, tokens.prompt()) {
            return Err(StopCause::ContextTooSmall { seen: tokens.prompt() }.into());
        }
        self.last_prompt = tokens.prompt() + tokens.output;
        Ok(answer)
    }

    /// Carries out the calls. The results come first, then one message with all pictures, because the interface allows
    /// only text in results.
    async fn use_tools(&mut self, calls: &[CallPieces]) -> Result<(), StopCause> {
        let mut pictures: Vec<Value> = Vec::new();
        let mut any_valid = false;
        for call in calls {
            let input = if call.arguments.trim().is_empty() {
                Ok(json!({}))
            } else {
                serde_json::from_str::<Value>(&call.arguments).map_err(|e| e.to_string())
            };
            any_valid |= input.is_ok();
            let done = self.link.call(&call.id, &call.name, input, Cancel::default(), None).await;
            let mut text = if done.is_error { format!("Error: {}", done.text) } else { done.text };
            if !done.images.is_empty() {
                if self.settings.images {
                    text.push_str("\n[The picture follows in the next message.]");
                    pictures.push(json!({ "type": "text", "text": format!("Picture from {}:", call.name) }));
                    pictures.extend(done.images.iter().map(image_part));
                } else {
                    text.push_str("\n[There is a picture, but this model cannot see it. Ask for the numbers instead.]");
                }
            }
            self.push(json!({ "role": "tool", "tool_call_id": call.id, "content": text }));
        }
        if let Some(said) = self.link.messages() {
            pictures.push(json!({ "type": "text", "text": format!("The user writes while you work:\n{said}") }));
        }
        if !pictures.is_empty() {
            self.push(json!({ "role": "user", "content": pictures }));
        }
        self.mistakes = if any_valid { 0 } else { self.mistakes + 1 };
        if self.mistakes >= MOST_MISTAKES { Err(StopCause::ToolsMisused) } else { Ok(()) }
    }

    /// Smaller models write a call as text, and the server passes it on as an answer. It is not carried out: nobody
    /// knows whether it was meant.
    fn looks_like_a_call(&self, text: &str) -> bool {
        const MARKS: [&str; 5] = ["<tool_call>", "[TOOL_CALLS]", "<function=", "<|tool_call", "<｜tool▁call"];
        let known = |v: &Value| v["name"].as_str().is_some_and(|n| self.link.catalogue().original(n).is_some());
        MARKS.iter().any(|m| text.contains(m))
            || serde_json::from_str::<Value>(text.trim().trim_matches('`').trim_start_matches("json"))
                .is_ok_and(|v| known(&v) || v.as_array().is_some_and(|a| a.iter().any(known)))
    }
}

#[async_trait]
impl Session for Conversation {
    async fn turn(&mut self, message: &str) -> Result<(), StopCause> {
        let mut text = self.preface.take().unwrap_or_default();
        append(&mut text, message);
        self.push(json!({ "role": "user", "content": text }));
        self.gauge.new_turn();
        loop {
            let mut answer = self.ask().await?;
            if !answer.refusal.is_empty() || answer.finish == "content_filter" {
                let explanation = Some(self.link.foreign(&answer.refusal)).filter(|t| !t.is_empty());
                return Err(StopCause::Refused { category: Some("content_filter".into()), explanation });
            }
            if answer.finish == "length" {
                return Err(StopCause::TooLong);
            }
            // Calls count, not `finish_reason`: some servers say `stop` although there are calls.
            if answer.calls.is_empty() {
                self.push(json!({ "role": "assistant", "content": answer.text }));
                if !self.looks_like_a_call(&answer.text) {
                    return Ok(());
                }
                self.mistakes += 1;
                if self.mistakes >= MOST_MISTAKES {
                    return Err(StopCause::ToolsMisused);
                }
                let text = "That was a tool call written as text; it was not carried out. Use the tool interface.";
                self.link.write(Line::Said { by: crate::transcript::Speaker::App, text: text.into() });
                self.push(json!({ "role": "user", "content": text }));
                continue;
            }
            tidy(&mut answer.calls, self.history.len());
            let calls: Vec<Value> = answer
                .calls
                .iter()
                .map(|c| {
                    // Servers that build the prompt from the history stumble over arguments that are not JSON.
                    let valid = serde_json::from_str::<Value>(&c.arguments).is_ok();
                    let arguments = if valid { c.arguments.as_str() } else { "{}" };
                    json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": arguments } })
                })
                .collect();
            let content = if answer.text.is_empty() { Value::Null } else { answer.text.clone().into() };
            self.push(json!({ "role": "assistant", "content": content, "tool_calls": calls }));
            self.use_tools(&answer.calls).await?;
            if self.link.is_stopped() {
                return Err(StopCause::Stopped);
            }
        }
    }
}

/// Puts the pieces of calls together. Pieces belong together by `index`; servers that leave it out send whole calls.
fn collect(calls: &mut Vec<CallPieces>, piece: &Value) {
    let index = piece["index"].as_u64();
    let id = piece["id"].as_str().unwrap_or_default();
    let name = piece["function"]["name"].as_str().unwrap_or_default();
    let at = match index {
        Some(_) => calls.iter().position(|c| c.index == index),
        None if !id.is_empty() => calls.iter().position(|c| c.id == id),
        None if name.is_empty() && !calls.is_empty() => Some(calls.len() - 1),
        None => None,
    };
    let at = at.unwrap_or_else(|| {
        calls.push(CallPieces { index, ..CallPieces::default() });
        calls.len() - 1
    });
    let call = &mut calls[at];
    if call.id.is_empty() {
        id.clone_into(&mut call.id);
    }
    // Some servers repeat the name in every piece, others cut it.
    if call.name != name {
        call.name.push_str(name);
    }
    match &piece["function"]["arguments"] {
        Value::String(more) => call.arguments.push_str(more),
        // Not a string but the object itself.
        object @ Value::Object(_) => call.arguments = object.to_string(),
        _ => {}
    }
}

/// Every call needs an id of its own; some servers send none or the same one twice.
fn tidy(calls: &mut [CallPieces], salt: usize) {
    for i in 0..calls.len() {
        let taken = calls[..i].iter().any(|c| c.id == calls[i].id);
        if calls[i].id.is_empty() || taken {
            calls[i].id = format!("call_{salt}_{i}");
        }
    }
}

fn count(usage: &Value) -> Tokens {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let details = &usage["prompt_tokens_details"];
    let cache_read = n(&details["cached_tokens"]);
    let written = n(&details["cache_write_tokens"]);
    Tokens {
        input: n(&usage["prompt_tokens"]).saturating_sub(cache_read + written),
        cache_read,
        cache_write_5m: written,
        cache_write_1h: 0,
        output: n(&usage["completion_tokens"]),
    }
}

fn judge(c: &Complaint, model: &str, clean: &dyn Fn(&str) -> String) -> Trouble {
    const EMPTY: [&str; 7] = [
        "insufficient_quota",
        "credit_balance_exhausted",
        "organization_spend_limit_exceeded",
        "project_spend_limit_exceeded",
        "api_key_spend_limit_exceeded",
        "organization_usage_limit_exceeded",
        "billing_hard_limit_reached",
    ];
    let error = &c.body["error"];
    let is_empty = [&error["code"], &error["type"]].iter().any(|v| v.as_str().is_some_and(|v| EMPTY.contains(&v)));
    let said = clean(c.message());
    match c.status {
        _ if is_empty => StopCause::QuotaUsedUp { resets_at: None }.into(),
        401 => StopCause::NotSignedIn { detail: said }.into(),
        402 => StopCause::QuotaUsedUp { resets_at: None }.into(),
        403 => StopCause::NotPermitted { detail: said }.into(),
        404 => StopCause::NoSuchModel { model: model.to_owned() }.into(),
        413 => StopCause::TooLong.into(),
        400 if error["code"] == "context_length_exceeded" || said.contains("context length") => {
            StopCause::TooLong.into()
        }
        400 if said.contains("does not support tools") || said.contains("tool-call-parser") => {
            StopCause::ToolsMisused.into()
        }
        // A server that is still loading the model.
        503 if said.to_lowercase().contains("load") => Trouble::Again(Again {
            after: c.retry_after,
            cause: StopCause::Unavailable { status: Some(503) },
            why: text!("the server is loading the model", "der Server lädt das Modell"),
        }),
        status if c.should_retry.unwrap_or_else(|| usually_passes(status)) => busy(c),
        status if status >= 500 => StopCause::Unavailable { status: Some(status) }.into(),
        status => StopCause::Unexpected(format!("the service refused the request ({status}: {said})")).into(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn models_that_are_not_here_are_known_by_their_name() {
        for name in ["gemma4:cloud", "gpt-oss:120b-cloud", " Qwen3:480B-Cloud "] {
            assert!(is_passed_on(name), "{name}");
        }
        for name in ["gemma4:26b", "gemma4", "cloudy:7b", "my-cloud-model:latest", ""] {
            assert!(!is_passed_on(name), "{name}");
        }
    }

    fn put_together(pieces: &[Value]) -> Vec<(String, String, String)> {
        let mut calls = Vec::new();
        for p in pieces {
            collect(&mut calls, p);
        }
        tidy(&mut calls, 7);
        calls.into_iter().map(|c| (c.id, c.name, c.arguments)).collect()
    }

    #[test]
    fn calls_are_put_together_in_every_dialect() {
        let call = |id: &str, name: &str, args: &str| (id.to_owned(), name.to_owned(), args.to_owned());
        // OpenAI: name and id first, then the arguments in pieces; two calls interleaved.
        let openai = [
            json!({"index":0,"id":"a","type":"function","function":{"name":"f","arguments":""}}),
            json!({"index":1,"id":"b","type":"function","function":{"name":"g","arguments":""}}),
            json!({"index":0,"function":{"arguments":"{\"x\":"}}),
            json!({"index":1,"function":{"arguments":"{}"}}),
            json!({"index":0,"function":{"arguments":"1}"}}),
        ];
        assert_eq!(put_together(&openai), [call("a", "f", "{\"x\":1}"), call("b", "g", "{}")]);
        // Whole calls without index or id; the same call twice is two calls.
        let whole =
            [json!({"function":{"name":"f","arguments":"{}"}}), json!({"function":{"name":"f","arguments":{"y":2}}})];
        assert_eq!(put_together(&whole), [call("call_7_0", "f", "{}"), call("call_7_1", "f", "{\"y\":2}")]);
        // The same id for two calls.
        let twice = [
            json!({"index":0,"id":"c","function":{"name":"f","arguments":"{}"}}),
            json!({"index":1,"id":"c","function":{"name":"g","arguments":"{}"}}),
        ];
        assert_eq!(put_together(&twice), [call("c", "f", "{}"), call("call_7_1", "g", "{}")]);
        // Pieces that repeat the name.
        let repeated = [
            json!({"index":0,"id":"d","function":{"name":"f","arguments":"{"}}),
            json!({"index":0,"id":"d","function":{"name":"f","arguments":"}"}}),
        ];
        assert_eq!(put_together(&repeated), [call("d", "f", "{}")]);
    }

    #[test]
    fn an_empty_account_is_not_tried_again() {
        let c = |status: u16, body: Value| Complaint { status, should_retry: None, retry_after: None, body };
        let clean = |s: &str| s.to_owned();
        let empty =
            c(429, json!({"error":{"type":"insufficient_quota","code":"credit_balance_exhausted","message":"x"}}));
        assert_eq!(judge(&empty, "m", &clean), Trouble::Stop(StopCause::QuotaUsedUp { resets_at: None }));
        let busy = c(429, json!({"error":{"type":"rate_limit_error","code":"slow_down","message":"x"}}));
        assert!(matches!(judge(&busy, "m", &clean), Trouble::Again(_)));
    }
}
