//! What the app hears about a run while it goes on.

use crate::tools::Progress;
use desk_core::model::{AiState, Usage};
use desk_core::text::Text;
use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum RunEvent {
    State {
        state: AiState,
    },
    /// The next piece of a text of the model. Pieces with the same `part` belong together; the numbers begin anew when a
    /// run is resumed.
    Text {
        #[ts(type = "number")]
        part: u64,
        more: String,
    },
    /// The same for a summary of its considerations. Many models send none.
    Thought {
        #[ts(type = "number")]
        part: u64,
        more: String,
    },
    /// The connection broke in the middle; the text of this part no longer counts.
    Withdrawn {
        #[ts(type = "number")]
        part: u64,
    },
    Call {
        call: String,
        tool: String,
        #[ts(type = "unknown")]
        input: Value,
    },
    CallProgress {
        call: String,
        done: f64,
        total: Option<f64>,
        text: String,
    },
    CallEnded {
        call: String,
        is_error: bool,
    },
    /// A message of the user reached the model.
    Delivered {
        text: String,
    },
    Usage {
        usage: Usage,
        basis: CostBasis,
    },
    /// How much of a subscription is used.
    Plan {
        plan: PlanUse,
    },
    /// Something went wrong for the moment; the next try follows by itself.
    Retrying {
        attempt: u32,
        of: u32,
        #[ts(type = "number")]
        wait_ms: u64,
        why: Text,
    },
    Notice {
        text: Text,
    },
}

/// What a cost figure means.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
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

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct PlanUse {
    /// `five_hour`, `seven_day` and whatever else the service names.
    pub window: String,
    /// 0 to 1.
    pub used: Option<f64>,
    pub resets_at: Option<String>,
    /// The user pays on top of the plan.
    pub paid_extra: bool,
}

impl RunEvent {
    pub(crate) fn progress(call: &str, p: Progress) -> Self {
        Self::CallProgress { call: call.to_owned(), done: p.done, total: p.total, text: p.text }
    }
}
