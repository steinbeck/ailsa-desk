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

pub use http::{Patience, address_of, is_loopback};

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

/// Notices when a server drops part of the conversation. Local servers do that without a word when it becomes too long,
/// usually at the beginning, where the instructions are. It shows in the number of tokens they count.
#[derive(Debug, Default)]
pub(crate) struct Gauge {
    sent: Weight,
    last: Option<u64>,
    doubts: u32,
}

impl Gauge {
    /// A new message of the user begins; servers may drop old thinking now, so the count may fall.
    pub fn new_turn(&mut self) {
        self.last = None;
    }

    /// Takes what was added since the last request and the count of the server; true if something was cut.
    pub fn is_cut(&mut self, added: Weight, seen: u64) -> bool {
        self.sent += added;
        if seen == 0 {
            // Not every server counts.
            return false;
        }
        // No tokenizer packs more than about six bytes of text and numbers into a token on average.
        if seen * 8 < self.sent.text {
            return true;
        }
        // Or the count stands still although there is more to read. Once may be a quirk, twice is not.
        let stands_still = self.last.is_some_and(|last| added.text >= 400 && seen < last + added.text / 16);
        self.doubts = if stands_still { self.doubts + 1 } else { 0 };
        self.last = Some(seen);
        self.doubts >= 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: u64) -> Weight {
        Weight { text: bytes, images: 0 }
    }

    #[test]
    fn a_cut_conversation_is_noticed_and_a_whole_one_is_not() {
        // Far too few tokens for what was sent.
        assert!(Gauge::default().is_cut(text(40_000), 4_096));
        // The count stands still at the limit of the server.
        let mut g = Gauge::default();
        let seen = [3_000, 4_090, 4_010, 4_096].map(|n| g.is_cut(text(4_000), n));
        assert_eq!(seen, [false, false, false, true]);
        // A normal conversation of numbers and words, with old thinking dropped at the second message of the user.
        let mut g = Gauge::default();
        assert!(!g.is_cut(text(30_000), 9_000));
        assert!(!g.is_cut(text(2_000), 9_600));
        g.new_turn();
        assert!(!g.is_cut(text(500), 8_000));
        assert!(!g.is_cut(text(500), 8_100));
        // A server that does not count.
        assert!(!Gauge::default().is_cut(text(1_000_000), 0));
    }
}
