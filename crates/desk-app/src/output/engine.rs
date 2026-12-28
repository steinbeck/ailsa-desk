//! What an engine was given and what it answered, line by line, so that every claim can be followed down to it.

use crate::app::App;
use crate::search::{CANDIDATES, StoredCandidates};
use desk_core::exec::Refusal;
use desk_core::model::{EngineRun, Id, SearchOutcome};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EngineRecord {
    pub run: Id,
    /// Atom of the project behind each number of the engine, starting at 1.
    pub atoms: Vec<Id>,
    /// One for each combination of the questions left open.
    pub parts: Vec<EnginePart>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EnginePart {
    /// `C5: CH2`; empty if nothing was open.
    pub choices: Vec<String>,
    pub outcome: SearchOutcome,
    /// Solutions of the engine, assignments counted separately.
    pub solutions: u32,
    pub seconds: f64,
    pub message: Option<String>,
    pub lines: Vec<EngineLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EngineLine {
    pub text: String,
    /// The atom, correlation, bond or rule the line was written for.
    pub about: Option<Id>,
}

pub fn record(app: &App, run: &Id) -> Result<EngineRecord, Refusal> {
    let state = app.state()?;
    let entity = state.get::<EngineRun>(run).ok_or_else(|| Refusal::not_found(run))?;
    let (inputs, stored) = app.with_desk(|desk| {
        let store = desk.store();
        Ok((store.artefact(run.as_str(), "input.json")?, store.artefact(run.as_str(), CANDIDATES)?))
    })?;
    let inputs: Vec<case_engine::engine::Input> =
        inputs.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let atoms =
        stored.and_then(|b| serde_json::from_slice::<StoredCandidates>(&b).ok()).map(|s| s.atoms).unwrap_or_default();
    let about = |from: &str| match from.strip_prefix("atom:") {
        Some(n) => n.parse::<usize>().ok().and_then(|i| atoms.get(i).cloned()),
        None => Some(Id::from(from)).filter(|id| state.get_entity(id).is_some()),
    };
    let parts = entity
        .combinations
        .iter()
        .enumerate()
        .map(|(i, c)| EnginePart {
            choices: c.choices.clone(),
            outcome: c.outcome,
            solutions: c.solutions,
            seconds: c.seconds,
            message: c.message.clone(),
            lines: inputs.get(i).map_or_else(Vec::new, |input| {
                input.lines.iter().map(|l| EngineLine { text: l.text.clone(), about: about(&l.from) }).collect()
            }),
        })
        .collect();
    Ok(EngineRecord { run: run.clone(), atoms, parts })
}
