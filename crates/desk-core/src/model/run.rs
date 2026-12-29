//! Searches, candidates and what was concluded.

use super::{Actor, Id, Origin, SearchSettings};
use crate::text::Text;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How a search ended. Nothing maps an incomplete search to "no solution".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum SearchOutcome {
    /// The engine was never started.
    NotRun,
    /// The input was rejected before or by the engine.
    Refused,
    /// The search was complete and nothing fits.
    NoSolution,
    /// The search was complete; these are all structures that fit.
    Solutions,
    /// Not every combination of the open alternatives was searched.
    CombinationLimit,
    /// Stopped at the largest number of solutions; there may be more.
    SolutionLimit,
    /// Stopped by the clock; there may be more.
    TimeLimit,
    Cancelled,
    /// The engine crashed or produced something unreadable.
    Failed,
}

impl SearchOutcome {
    /// Everything that fits has been listed.
    pub fn is_complete(self) -> bool {
        matches!(self, Self::NoSolution | Self::Solutions)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    Done,
}

/// One combination of the alternatives left open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Combination {
    /// The choices that make up this combination: `C5: CH2`, `N1: sp2`. Empty if nothing was open.
    pub choices: Vec<String>,
    pub outcome: SearchOutcome,
    pub solutions: u32,
    pub seconds: f64,
    /// Message of the engine if it refused or failed.
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct EngineRun {
    pub id: Id,
    pub engine: String,
    pub engine_version: String,
    pub state: RunState,
    pub outcome: SearchOutcome,
    pub settings: SearchSettings,
    /// Journal number of the state that was searched; later changes of the problem make the run out of date.
    #[ts(type = "number")]
    pub of_step: u64,
    /// Fingerprint of the searched problem.
    pub problem: String,
    pub combinations: Vec<Combination>,
    /// Combinations of open alternatives not searched because of the limit.
    pub combinations_skipped: u32,
    /// Solutions of the engine, atom assignments counted separately.
    pub solutions: u32,
    /// Different structures.
    pub structures: u32,
    /// Structures removed because they violate something the engine could not express, with the reason.
    pub removed: Vec<Removed>,
    pub seconds: f64,
    /// The input was edited by hand and no longer follows from the atoms and links shown.
    pub manual_input: bool,
    /// Parts of the problem this engine did not use.
    pub unused: Vec<UnusedPart>,
    pub origin: Origin,
}

/// Something the project says that an engine left aside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct UnusedPart {
    /// `links`, `bonds`, `rules`, `fragments`, `forbidden_rings`, `symmetry`, `bredt`, `hydrogens`, `hybridisation`, `extra`.
    pub part: String,
    /// How many entries this is about; 0 if it is not made of single entries.
    pub entries: u32,
    /// The app removed the structures that violate it.
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Removed {
    pub count: u32,
    pub because: String,
}

/// Order of the candidates of a run by predicted shifts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Ranking {
    pub id: Id,
    pub run: Id,
    /// `shiftpred 1.2.0, accurate`.
    pub predictor: String,
    pub solvent: Option<String>,
    /// Best candidates; the complete list is stored beside the journal.
    pub best: Vec<Ranked>,
    pub total: u32,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Ranked {
    pub rank: u32,
    /// InChIKey of the constitution. Tautomers can share it; with the SMILES it names one structure.
    pub key: String,
    pub smiles: String,
    /// Mean absolute deviation in ppm.
    pub mean_deviation: f64,
    pub largest_deviation: f64,
    /// Atom with the largest deviation.
    pub largest_at: Option<Id>,
    /// Logarithm of the evidence relative to the best candidate, 0 for the best. Not a probability.
    pub support: f64,
    /// The data at hand do not separate this candidate from the best one.
    pub tied: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Favoured,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Judgement {
    pub id: Id,
    /// InChIKey of the candidate.
    pub key: String,
    pub smiles: String,
    pub verdict: Verdict,
    pub reason: String,
    pub origin: Origin,
}

/// What can be said at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ConclusionKind {
    /// One constitution is proposed.
    Proposal,
    /// Several constitutions fit; the data do not decide.
    Undecided,
    /// Nothing found fits the data.
    NothingFits,
    /// The data are not sufficient for a statement.
    NotEnoughData,
}

/// A sentence with the entities it rests on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Statement {
    pub text: String,
    pub refs: Vec<Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Conclusion {
    pub id: Id,
    pub kind: ConclusionKind,
    /// InChIKey and SMILES of the proposed structure.
    pub key: Option<String>,
    pub smiles: Option<String>,
    pub ranking: Option<Id>,
    /// The search it rests on. None: there was none with these entries, or an older version did not write it down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub run: Option<Id>,
    pub support: Vec<Statement>,
    pub open: Vec<Statement>,
    /// The sentences among them that the app offered, in both languages. A statement itself is kept in the language in which it
    /// was made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Text>>", optional)]
    pub both: Vec<Text>,
    pub withdrawn: bool,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    // In this order: the gravest counts if several looked.
    /// The attempt to refute it failed.
    Holds,
    /// It may be right, but these objections remain.
    Objections,
    /// It contradicts the data.
    Refuted,
}

/// An independent attempt to refute a conclusion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Review {
    pub id: Id,
    pub of: Id,
    pub verdict: ReviewVerdict,
    pub findings: Vec<Statement>,
    pub origin: Origin,
}

/// Somebody compared the signals with a database of known compounds, or an AI tried to.
///
/// Looking up is not elucidation: it changes nothing in the project but leaves this note, so that a report can say
/// whether a conclusion was drawn without knowing what is in the database. What was found is left out on purpose. A
/// project is read by AI runs, and names or structures in it would turn elucidation into recall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Lookup {
    pub id: Id,
    pub by: Actor,
    /// `false`: an AI asked, was refused and learned nothing.
    pub allowed: bool,
    /// Number of 13C signals compared.
    pub signals: u32,
    pub formula: Option<String>,
    /// ppm; none for the usual one, which depends on the shift.
    pub tolerance: Option<f64>,
    /// Name and version of the database.
    pub database: String,
    /// The conclusion that stood at that moment.
    pub conclusion: Option<Id>,
}

impl Lookup {
    /// Whether whoever drew this conclusion could already know what the database holds.
    pub fn came_before(&self, conclusion: &Id) -> bool {
        self.allowed && self.conclusion.as_ref() != Some(conclusion)
    }
}
