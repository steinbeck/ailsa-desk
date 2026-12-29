//! What an engine was given and what it answered, line by line, so that every claim can be followed down to it.

use crate::app::App;
use crate::engines;
use crate::search::{CANDIDATES, StoredCandidates};
use desk_core::exec::Refusal;
use desk_core::model::{EngineRun, Id, SearchOutcome};
use desk_core::problem_of::pose;
use desk_core::state::State;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Inputs shown of a search that is not kept.
const SHOWN: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EngineRecord {
    /// None for the search that follows every change; it leaves no numbers behind.
    pub run: Option<Id>,
    /// Atom of the project behind each number of the engine, starting at 1.
    pub atoms: Vec<Id>,
    /// One for each combination of the questions left open.
    pub parts: Vec<EnginePart>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EnginePart {
    /// `C5: CH2`; empty if nothing was open.
    pub choices: Vec<String>,
    pub outcome: Option<SearchOutcome>,
    /// Solutions of the engine, assignments counted separately.
    pub solutions: Option<u32>,
    pub seconds: Option<f64>,
    pub message: Option<String>,
    pub lines: Vec<EngineLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EngineLine {
    pub text: String,
    /// The atom, correlation, bond or rule the line was written for.
    pub about: Option<Id>,
}

/// What a search was given and answered; without a run what the present entries give.
pub fn record(app: &App, run: Option<&Id>) -> Result<EngineRecord, Refusal> {
    let state = app.state()?;
    let Some(run) = run else { return present(app, &state) };
    let entity = state.get::<EngineRun>(run).ok_or_else(|| Refusal::not_found(run))?;
    let (inputs, stored) = app.with_desk(|desk| {
        let store = desk.store();
        Ok((store.artefact(run.as_str(), "input.json")?, store.artefact(run.as_str(), CANDIDATES)?))
    })?;
    let inputs: Vec<case_engine::engine::Input> =
        inputs.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let atoms =
        stored.and_then(|b| serde_json::from_slice::<StoredCandidates>(&b).ok()).map(|s| s.atoms).unwrap_or_default();
    let about = |from: &str| about(&state, &atoms, from);
    let parts = entity
        .combinations
        .iter()
        .enumerate()
        .map(|(i, c)| EnginePart {
            choices: c.choices.clone(),
            outcome: Some(c.outcome),
            solutions: Some(c.solutions),
            seconds: Some(c.seconds),
            message: c.message.clone(),
            lines: inputs.get(i).map_or_else(Vec::new, |input| {
                input.lines.iter().map(|l| EngineLine { text: l.text.clone(), about: about(&l.from) }).collect()
            }),
        })
        .collect();
    Ok(EngineRecord { run: Some(run.clone()), atoms, parts })
}

/// The entity a line was written for.
fn about(state: &State, atoms: &[Id], from: &str) -> Option<Id> {
    match from.strip_prefix("atom:") {
        Some(n) => atoms.get(n.parse::<usize>().ok()?).cloned(),
        None => Some(Id::from(from)).filter(|id| state.get_entity(id).is_some()),
    }
}

fn present(app: &App, state: &State) -> Result<EngineRecord, Refusal> {
    let posed = pose(state);
    let engine = engines::chosen(app, &posed)?;
    let most = SHOWN.min(state.search().max_combinations as usize);
    let combinations = posed.problem.combinations(most);
    let part = |choices: &[String], input: Result<case_engine::engine::Input, _>| {
        let input = input.unwrap_or_default();
        let lines = input.lines.iter();
        EnginePart {
            choices: choices.to_vec(),
            outcome: None,
            solutions: None,
            seconds: None,
            message: None,
            lines: lines
                .map(|l| EngineLine { text: l.text.clone(), about: about(state, &posed.atoms, &l.from) })
                .collect(),
        }
    };
    let parts = combinations.list.iter();
    let parts = parts.map(|c| {
        let settled = posed.problem.with_valences(&c.valences);
        part(&c.choices, engine.input(&settled, &c.assignment, posed.max_solutions))
    });
    Ok(EngineRecord { run: None, parts: parts.collect(), atoms: posed.atoms.clone() })
}
