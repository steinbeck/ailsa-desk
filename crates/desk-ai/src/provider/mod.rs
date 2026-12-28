//! The services an AI can come from.

pub mod anthropic;
pub mod claude_code;
mod http;
pub mod openai;

use crate::link::Link;
use crate::secret::Secret;
use crate::stop::StopCause;
use crate::transcript::Past;
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;

pub use http::Patience;

/// A connection the user has set up. It translates between one service and the [`Link`] and decides nothing.
#[async_trait]
pub trait Provider: Send + Sync {
    /// As shown to the user and written into the record.
    fn name(&self) -> String;

    /// Whether a run could start. Sends nothing of the project and costs nothing.
    async fn check(&self) -> Result<Readiness, StopCause>;

    /// Whether a cost limit can be watched.
    fn knows_price(&self, model: &str) -> bool;

    /// Keys that must never appear in the transcript.
    fn secrets(&self) -> Vec<Secret> {
        Vec::new()
    }

    /// Prepares a conversation, new or continued. Must notice if the tools are not exactly those of the link.
    async fn open(&self, task: Task, link: Arc<Link>) -> Result<Box<dyn Session>, StopCause>;
}

/// A conversation. The end of a turn is `Ok` if the model has nothing more to do.
#[async_trait]
pub trait Session: Send {
    async fn turn(&mut self, message: &str) -> Result<(), StopCause>;
    async fn close(&mut self) {}
}

pub struct Task {
    pub model: String,
    pub effort: Option<String>,
    pub system: String,
    pub past: Past,
}

/// What the check found out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Readiness {
    /// Version of the program or service, if it says so.
    pub version: Option<String>,
    /// How the user is known there: `claude.ai`, `api_key`, …
    pub sign_in: Option<String>,
    /// Name of the plan, if use is covered by one.
    pub plan: Option<String>,
    /// Each run costs money beyond a plan.
    pub billed: bool,
    /// Models the service offers, if it tells.
    pub models: Vec<String>,
}

/// Rough size of what is sent, to know beforehand what it will cost and to notice when a server drops part of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Weight {
    /// Bytes of text the model has to read. Thinking is left out, because servers drop it from older messages.
    pub text: u64,
    pub images: u64,
}

impl Weight {
    pub fn of(value: &Value) -> Self {
        match value {
            Value::String(s) => Self { text: s.len() as u64, images: 0 },
            Value::Array(a) => a.iter().map(Self::of).fold(Self::default(), |a, b| a + b),
            Value::Object(o) => {
                if o.get("type").is_some_and(|t| t == "thinking" || t == "redacted_thinking") {
                    return Self::default();
                }
                if o.contains_key("image_url") || o.get("type").is_some_and(|t| t == "image") {
                    return Self { text: 0, images: 1 };
                }
                o.iter()
                    .map(|(k, v)| Self { text: k.len() as u64, images: 0 } + Self::of(v))
                    .fold(Self::default(), |a, b| a + b)
            }
            _ => Self { text: 1, images: 0 },
        }
    }

    /// About so many tokens: four bytes each, and what a picture of the largest size costs.
    pub fn tokens(&self) -> u64 {
        self.text / 4 + self.images * 4_784
    }
}

impl std::ops::Add for Weight {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self { text: self.text + other.text, images: self.images + other.images }
    }
}
impl std::ops::AddAssign for Weight {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

/// Local servers cut a conversation that is too long without a word. It shows in the number of tokens they count: no
/// tokenizer packs more than about six bytes of text and numbers into one on average.
pub(crate) fn is_cut(tokens_seen: u64, sent: &Weight) -> bool {
    tokens_seen > 0 && tokens_seen * 8 < sent.text
}
