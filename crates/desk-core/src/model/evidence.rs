//! AI runs and the permission to send data.

use super::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why an AI run is not moving, or how it ended. Each state is explained to the user in its own words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AiState {
    Running,
    /// Paused by the user.
    Paused,
    /// The AI asked something and waits for the answer.
    Asking {
        question: String,
    },
    /// The user works by hand; the AI continues after hand-back.
    TakenOver,
    Finished,
    Stopped,
    LimitReached {
        what: String,
    },
    QuotaUsedUp {
        resets_at: Option<String>,
    },
    Refused {
        explanation: String,
    },
    NotSignedIn,
    Offline,
    /// The service answered with a model that was not asked for.
    OtherModel {
        asked: String,
        got: String,
    },
    /// The app ended while the run was going on.
    Interrupted,
    Failed {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum AiRole {
    /// Works on the case.
    Solver,
    /// Tries to refute a conclusion.
    Reviewer,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Usage {
    #[ts(type = "number")]
    pub input_tokens: u64,
    #[ts(type = "number")]
    pub output_tokens: u64,
    #[ts(type = "number")]
    pub cache_read_tokens: u64,
    #[ts(type = "number")]
    pub cache_write_tokens: u64,
    /// In US dollars, computed from public prices or reported by the service; none if unknown.
    pub cost_usd: Option<f64>,
    pub requests: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AiRun {
    pub id: Id,
    pub role: AiRole,
    /// Name of the connection as set up by the user: `Claude Code`, `Claude API`, `Ollama on this computer`.
    pub provider: String,
    pub model: String,
    /// Version of the instruction files in `strategy/`.
    pub strategy: String,
    pub state: AiState,
    pub usage: Usage,
    pub limit_usd: Option<f64>,
    #[ts(type = "number | null")]
    pub limit_tokens: Option<u64>,
    /// Token the provider needs to continue the conversation. No secret.
    pub session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Consent {
    pub id: Id,
    /// Whom the data go to: `Anthropic (Claude Code)`, `api.example.org`.
    pub recipient: String,
    /// What the user agreed to, as shown.
    pub scope: String,
    pub given_at: String,
}
