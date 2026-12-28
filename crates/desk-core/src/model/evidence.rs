//! AI runs and the permission to send data.

use super::Id;
use crate::command::Command;
use crate::text;
use crate::text::Text;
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
        /// Set if it wants to change what a person decided: exactly this is agreed to or not.
        #[serde(default, deserialize_with = "wish_if_understood")]
        wants: Option<Box<Wish>>,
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
        /// The words of the service, if it gave any.
        explanation: String,
        /// What it means and what can be done.
        #[serde(default)]
        text: Text,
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
    /// The service is overloaded or disturbed; the run can be continued later.
    Unavailable,
    /// Something has to be put right first: a program is missing or too old, the model or the permission is not there.
    NotReady {
        text: Text,
    },
    Failed {
        text: Text,
    },
}

/// A command of an AI that needs the agreement of a person, and what the core said about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Wish {
    pub command: Command,
    pub text: Text,
    /// What would change, in words a person can answer; the most important first.
    #[serde(default)]
    pub changes: Vec<Altered>,
    /// How many further changes there are.
    #[serde(default)]
    pub more: u32,
    /// Why the AI wants it.
    #[serde(default)]
    pub why: Option<String>,
    /// The step in which the person decided it.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub step: Option<u64>,
}

/// One thing before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Altered {
    pub what: Text,
    pub before: Text,
    pub after: Text,
}

/// A wish is over with its run. One for a command that no longer exists must not keep the project from opening.
fn wish_if_understood<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Box<Wish>>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(from)?).unwrap_or_default())
}

impl AiState {
    /// The run is going on, even if it waits for somebody.
    pub fn is_live(&self) -> bool {
        matches!(self, Self::Running | Self::Paused | Self::Asking { .. } | Self::TakenOver)
    }
}

/// What a cost figure means.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum CostBasis {
    /// Billed to the user, computed from public or entered prices or reported by the service.
    Billed,
    /// Covered by a subscription; the figure is what the same use would cost at list price.
    ListPrice,
    /// Runs on a computer of the user.
    Free,
    #[default]
    Unknown,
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
    #[serde(default)]
    pub basis: CostBasis,
    pub requests: u32,
}

impl Usage {
    /// Tokens that count against a limit and are shown: everything that was read anew or written. Reading the same again
    /// from the cache costs almost nothing and would make the number useless.
    pub fn counted(&self) -> u64 {
        self.input_tokens + self.cache_write_tokens + self.output_tokens
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AiRun {
    pub id: Id,
    pub role: AiRole,
    /// The conclusion a reviewer looks at.
    #[serde(default)]
    pub about: Option<Id>,
    /// Name of the connection as set up by the user: `Claude Code`, `Claude API`, `Ollama on this computer`.
    pub provider: String,
    /// Which connection of the settings this is.
    pub service: String,
    /// Whom the data go to and where, as agreed to in a [`Consent`].
    pub recipient: String,
    pub address: String,
    pub model: String,
    /// How much the model considers, in the words of the service; none leaves it to the service.
    pub effort: Option<String>,
    /// Version of the instruction files in `strategy/`.
    pub strategy: String,
    pub state: AiState,
    pub usage: Usage,
    pub limit_usd: Option<f64>,
    #[ts(type = "number | null")]
    pub limit_tokens: Option<u64>,
    /// Last step of the journal the AI has been told about. What others changed after it is news when the run goes on.
    #[ts(type = "number")]
    pub told: u64,
}

/// What is sent to an AI service. Agreed to one by one, so that a kind added later is asked for. Titles, file names, paths
/// and comments of the data are never sent: they often name the compound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum DataKind {
    /// Formula, charge, solvent, exact mass.
    Sample,
    /// Positions, intensities and integrals of the peaks, and stretches of spectra as numbers.
    Peaks,
    /// Drawings of spectra and parts of them.
    Pictures,
    /// Atoms, correlations, rules, fragments, candidates and what was concluded.
    Structure,
    Notes,
}

impl DataKind {
    pub const ALL: [Self; 5] = [Self::Sample, Self::Peaks, Self::Pictures, Self::Structure, Self::Notes];

    pub fn text(self) -> Text {
        match self {
            Self::Sample => text!("formula, solvent and mass", "Summenformel, Lösungsmittel und Masse"),
            Self::Peaks => text!("peak lists and integrals", "Signallisten und Integrale"),
            Self::Pictures => text!("pictures of the spectra", "Bilder der Spektren"),
            Self::Structure => {
                text!("atoms, correlations and candidate structures", "Atome, Korrelationen und Strukturvorschläge")
            }
            Self::Notes => text!("your notes", "Deine Notizen"),
        }
    }
}

/// Agreement to send data of this project to one recipient at one address: the record that somebody gave it. It counts only
/// for the app that took it down, on that computer. A project file is passed on, an agreement is not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Consent {
    pub id: Id,
    /// Whom the data go to, as shown: `Anthropic, through Claude Code`.
    pub recipient: String,
    /// Where they go: `api.anthropic.com`, `localhost:11434`.
    pub address: String,
    pub kinds: Vec<DataKind>,
    /// Drawn at random when it was given; the app that asked keeps the same mark in its own folder. Empty in older files.
    #[serde(default)]
    pub mark: String,
}
