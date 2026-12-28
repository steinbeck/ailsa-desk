//! The record of a run: one JSON object per line. The app stores the lines in the project; a run can be continued from
//! them, and a person can read what was said.

use crate::tools::Png;
use desk_core::model::{AiState, Usage, Wish};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Record {
    pub at: String,
    #[serde(flatten)]
    pub line: Line,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum Line {
    /// A run begins or goes on after an interruption.
    Start {
        provider: String,
        model: String,
        effort: Option<String>,
        strategy: String,
        /// The instructions in full.
        system: String,
        tools: Vec<String>,
        /// Fingerprint of everything that precedes the messages in a request.
        prefix: String,
        resumed: bool,
    },
    /// Name of the conversation at the provider.
    Session {
        id: String,
    },
    /// Text sent to the model outside of a tool result.
    Said {
        by: Speaker,
        text: String,
    },
    Text {
        text: String,
    },
    Thought {
        text: String,
    },
    Call {
        call: String,
        tool: String,
        #[ts(type = "unknown")]
        input: Value,
    },
    Result {
        call: String,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<ImageRef>,
        #[serde(default)]
        is_error: bool,
    },
    Question {
        text: String,
        /// Set if it was about a decision of a person.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wish: Option<Box<Wish>>,
    },
    Answer {
        text: String,
    },
    /// A message of the conversation exactly as it is sent to the service, as JSON text. Thinking in it is only valid
    /// if every byte before it stays the same. Written for the providers that keep no conversation themselves.
    Message {
        raw: String,
    },
    Usage {
        usage: Usage,
    },
    Retry {
        attempt: u32,
        why: String,
    },
    Notice {
        text: String,
    },
    State {
        state: AiState,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    User,
    App,
}

/// A picture in the record: enough to recognise it, since the app can draw it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ImageRef {
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

impl From<&Png> for ImageRef {
    fn from(png: &Png) -> Self {
        let (width, height) = png.size().unwrap_or_default();
        let sha256 = Sha256::digest(&png.0).iter().map(|b| format!("{b:02x}")).collect();
        Self { sha256, width, height }
    }
}

/// What is known of a run that was going on before.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Past {
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The instructions the run was started with.
    pub system: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) prefix: Option<String>,
    pub session: Option<String>,
    pub usage: Usage,
    pub(crate) history: Vec<String>,
    pub(crate) lines: Vec<Line>,
}

impl Past {
    /// Reads the stored lines. Lines that cannot be read, such as the last one after a crash, are skipped.
    pub fn read<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut past = Self::default();
        for line in lines {
            let Ok(record) = serde_json::from_str::<Record>(line) else { continue };
            match &record.line {
                Line::Start { provider, model, effort, system, prefix, .. } => {
                    if past.prefix.as_ref().is_some_and(|p| p != prefix) {
                        past.history.clear();
                    }
                    past.provider = Some(provider.clone());
                    past.model = Some(model.clone());
                    past.effort = effort.clone();
                    past.system = Some(system.clone());
                    past.prefix = Some(prefix.clone());
                }
                Line::Session { id } => past.session = Some(id.clone()),
                Line::Usage { usage } => past.usage = usage.clone(),
                Line::Message { raw } => past.history.push(raw.clone()),
                _ => {}
            }
            if !matches!(record.line, Line::Message { .. }) {
                past.lines.push(record.line);
            }
        }
        past
    }

    /// What to tell a model first if there was a conversation, but its messages cannot be sent again.
    pub(crate) fn preface(&self) -> Option<String> {
        (self.history.is_empty() && !self.lines.is_empty()).then(|| self.retell())
    }

    /// The run so far as text, for a provider that no longer has the conversation.
    pub(crate) fn retell(&self) -> String {
        const MOST: usize = 60_000;
        let mut told = Vec::new();
        for line in &self.lines {
            let short = |s: &str, n: usize| {
                if s.chars().count() > n {
                    format!("{}…", s.chars().take(n).collect::<String>())
                } else {
                    s.to_owned()
                }
            };
            match line {
                Line::Said { by: Speaker::User, text } => told.push(format!("User: {text}")),
                Line::Said { by: Speaker::App, text } => told.push(format!("App: {}", short(text, 2000))),
                Line::Text { text } => told.push(format!("You: {text}")),
                Line::Call { tool, input, .. } => {
                    told.push(format!("You called {tool} {}", short(&input.to_string(), 400)))
                }
                Line::Result { text, .. } => told.push(format!("Result: {}", short(text, 400))),
                Line::Question { text, .. } => told.push(format!("You asked: {text}")),
                Line::Answer { text } => told.push(format!("The user answered: {text}")),
                _ => {}
            }
        }
        let mut size = 0;
        let kept: Vec<String> = told
            .into_iter()
            .rev()
            .take_while(|t| {
                size += t.len();
                size <= MOST
            })
            .collect();
        format!(
            "This run was interrupted and continues in a new conversation. The record of what happened before follows; \
             the project itself is up to date and can be read with the tools.\n\n{}",
            kept.into_iter().rev().collect::<Vec<_>>().join("\n")
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_torn_last_line_does_no_harm() {
        let line = |l: Line| serde_json::to_string(&Record { at: "2026-01-01T00:00:00Z".into(), line: l }).unwrap();
        let raw = "{\"role\":\"user\",\"content\":\"a  b\",\"n\":0.1000}".to_owned();
        let lines = [
            line(Line::Session { id: "s1".into() }),
            line(Line::Message { raw: raw.clone() }),
            line(Line::Text { text: "Hello".into() }),
            line(Line::Text { text: "Torn".into() })[..30].to_owned(),
        ];
        let past = Past::read(lines.iter().map(String::as_str));
        assert_eq!(past.session.as_deref(), Some("s1"));
        assert_eq!(past.history, [raw]);
        assert!(past.retell().ends_with("You: Hello"));
    }
}
