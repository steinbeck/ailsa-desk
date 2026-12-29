//! Does the answer stay the same if some correlations reach further than usual?
//!
//! The searches with one and two long correlations are ordinary searches of the project: they stay in the record, and what
//! is said about them later rests on something that can be looked up. Here they are started one after the other and laid
//! side by side.

use crate::app::{App, Event, JobState};
use crate::candidates::{self, Candidate, found, of_run};
use crate::insight::name_of_link;
use crate::search::{self, LiveState, StoredCandidates};
use case_engine::check::violated;
use case_engine::problem::{LinkKind, Problem, Statement};
use case_engine::search::Cancel;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, EngineRun, Id, Link, RunState, SearchOutcome};
use desk_core::problem_of::{Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use ts_rs::TS;

pub const JOB: &str = "stability";
/// So many long correlations are tried.
pub const MOST: u8 = 2;
/// Candidates of a search among which the present first one is looked for.
const LISTED: usize = 200;

/// A correlation by its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct LongLink {
    pub id: Id,
    pub text: Text,
}

/// A correlation that keeps to a reach of its own in every search. It is never one of those allowed to be long.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OwnReach {
    pub id: Id,
    pub text: Text,
    /// Bonds between the nuclei, from and to.
    pub reach: [u8; 2],
}

/// The result with a number of long correlations allowed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Stage {
    pub allowed: u8,
    /// The search it is taken from; none for the present result, which is not kept, and for one not made yet.
    pub run: Option<Id>,
    /// None: not searched yet.
    pub outcome: Option<SearchOutcome>,
    pub structures: u32,
    /// Otherwise there may be more.
    pub complete: bool,
    /// First in the order by shifts; none without an order.
    pub first: Option<Candidate>,
    /// Correlations that would be longer than usual in this one.
    pub long: Vec<LongLink>,
    /// Whether it is the first one of the present result.
    pub stays: Option<bool>,
    /// The place the first one of the present result has here.
    pub place: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Stability {
    /// Why the question makes no sense for the present entries.
    pub refused: Option<Text>,
    /// With none, one and two long correlations.
    pub stages: Vec<Stage>,
    /// Correlations in use that have no part in this question.
    pub own: Vec<OwnReach>,
}

/// Correlations in use whose reach somebody set to other than the usual numbers of bonds.
pub fn own_reach(state: &State, posed: &Posed) -> Vec<OwnReach> {
    let used = posed.problem.links.iter().filter(|l| l.used && l.kind != LinkKind::OneBond);
    used.filter_map(|l| {
        let (from, to) = l.reach?;
        let link = state.get::<Link>(&Id::from(l.id.as_str()))?;
        Some(OwnReach { id: link.id.clone(), text: Text::same(name_of_link(state, link)), reach: [from, to] })
    })
    .collect()
}

fn with_long(posed: &Posed, n: u8) -> String {
    let mut posed = posed.clone();
    posed.problem.long_range = n;
    posed.fingerprint()
}

/// The last search of the present entries with so many long correlations that came to its end.
pub fn finished<'s>(state: &'s State, posed: &Posed, n: u8) -> Option<&'s EngineRun> {
    let wanted = with_long(posed, n);
    let ended = |r: &&EngineRun| {
        // One stopped by a limit is an answer, too: there are at least so many.
        let limit = matches!(r.outcome, SearchOutcome::TimeLimit | SearchOutcome::SolutionLimit);
        r.state == RunState::Done && r.problem == wanted && (r.outcome.is_complete() || limit)
    };
    state.all::<EngineRun>().filter(ended).last()
}

fn applies(posed: &Posed) -> Result<(), Text> {
    if let Some(text) = posed.unlike() {
        return Err(text);
    }
    if posed.by_hand.is_some() {
        return Err(text!(
            "The LSD input is written by hand; how far correlations reach is decided there.",
            "Die LSD-Eingabe ist von Hand geschrieben; wie weit Korrelationen reichen, entscheidet sich dort."
        ));
    }
    if posed.engine != "lsd" {
        return Err(text!(
            "The engine chosen does not use correlations.",
            "Die gewählte Engine verwendet keine Korrelationen."
        ));
    }
    if posed.problem.long_range > 0 {
        return Err(text!(
            "The settings already allow long-range couplings in every search.",
            "Die Einstellungen erlauben schon in jeder Suche Fernkopplungen."
        ));
    }
    if !posed.problem.links.iter().any(|l| l.used && l.kind == LinkKind::Hmbc && l.reach.is_none()) {
        return Err(text!(
            "No HMBC correlation with the usual reach is in use.",
            "Es ist keine HMBC-Korrelation mit üblicher Reichweite in Gebrauch."
        ));
    }
    Ok(())
}

/// Correlations that are longer than usual in the assignment a candidate is shown with.
fn long_in(state: &State, problem: &Problem, stored: &StoredCandidates, first: &Candidate) -> Vec<LongLink> {
    let strict = Problem { long_range: 0, ..problem.clone() };
    let Some((_, structure)) = found(stored, first) else { return Vec::new() };
    violated(&strict, structure)
        .into_iter()
        .filter_map(|s| match s {
            Statement::Link { id } => state.get::<Link>(&Id::from(id.as_str())),
            _ => None,
        })
        .map(|l| LongLink { id: l.id.clone(), text: Text::same(name_of_link(state, l)) })
        .collect()
}

/// What is known so far.
pub fn look(app: &App, state: &State) -> Result<Stability, Refusal> {
    let posed = pose(state);
    let refused = applies(&posed).err();
    if refused.is_some() {
        return Ok(Stability { refused, stages: Vec::new(), own: Vec::new() });
    }
    let mut stages: Vec<Stage> = Vec::new();
    for allowed in 0..=MOST {
        let mut stage = Stage {
            allowed,
            run: None,
            outcome: None,
            structures: 0,
            complete: false,
            first: None,
            long: Vec::new(),
            stays: None,
            place: None,
        };
        let known: Option<(String, Arc<StoredCandidates>)> = if let Some(run) = finished(state, &posed, allowed) {
            stage.run = Some(run.id.clone());
            stage.outcome = Some(run.outcome);
            stage.structures = run.structures;
            of_run(app, &run.id).map(|s| (run.id.to_string(), Arc::new(s)))
        } else if allowed == 0
            && let Some((live, stored)) = app.live.now()
            && let LiveState::Done { outcome, structures, .. } = live.state
            && live.problem == posed.fingerprint()
        {
            stage.outcome = Some(outcome);
            stage.structures = structures;
            Some((live.problem, stored))
        } else {
            None
        };
        stage.complete = stage.outcome.is_some_and(SearchOutcome::is_complete);
        if let Some((name, stored)) = known
            && !stored.candidates.is_empty()
        {
            let list = candidates::list(app, &name, &stored, state, LISTED)?;
            stage.first = list.items.first().filter(|_| list.unranked.is_none()).cloned();
            if let Some(first) = &stage.first {
                stage.long = long_in(state, &posed.problem, &stored, first);
            }
            if let Some(present) = stages.first().and_then(|s| s.first.as_ref()) {
                stage.stays = stage.first.as_ref().map(|f| f.same(present));
                stage.place = list.items.iter().find(|c| c.same(present)).map(|c| c.rank);
            }
        }
        stages.push(stage);
    }
    Ok(Stability { refused: None, stages, own: own_reach(state, &posed) })
}

fn tell(app: &App, job: u64, done: usize, of: usize, n: u8) {
    let text = match n {
        1 => text!("one long-range coupling", "eine Fernkopplung"),
        n => text!("{} long-range couplings", "{} Fernkopplungen"; n),
    };
    let state = JobState::Running { done: done as u64, total: Some(of as u64), text: Some(text), time: None };
    app.tell(Event::Job { job, kind: JOB.into(), about: None, state });
}

/// Starts the searches that are missing and returns at once.
pub fn start(app: &Arc<App>, actor: &Actor) -> Result<(), Refusal> {
    let state = app.state()?;
    let posed = pose(&state);
    applies(&posed).map_err(Refusal::invalid)?;
    let missing: Vec<u8> = (1..=MOST).filter(|n| finished(&state, &posed, *n).is_none()).collect();
    let going_on =
        |n: &u8| state.all::<EngineRun>().any(|r| r.state == RunState::Running && r.problem == with_long(&posed, *n));
    if missing.iter().any(going_on) {
        return Err(Refusal::invalid(text!("This search is already going on.", "Diese Suche läuft schon.")));
    }
    if missing.is_empty() {
        return Ok(());
    }
    let (job, cancel) = app.begin_job(JOB, None);
    tell(app, job, 0, missing.len(), missing[0]);
    let (app, actor) = (Arc::clone(app), actor.clone());
    std::thread::spawn(move || {
        let state = match one_by_one(&app, &actor, &posed, &missing, job, &cancel) {
            Ok(()) if cancel.is_cancelled() => JobState::Cancelled,
            Ok(()) => JobState::Finished,
            Err(e) => JobState::Failed { text: e.text },
        };
        app.end_job(job, JOB, None, state);
    });
    Ok(())
}

fn one_by_one(
    app: &Arc<App>,
    actor: &Actor,
    posed: &Posed,
    missing: &[u8],
    job: u64,
    cancel: &Cancel,
) -> Result<(), Refusal> {
    for (i, n) in missing.iter().enumerate() {
        tell(app, job, i, missing.len(), *n);
        if pose(&*app.state()?).fingerprint() != posed.fingerprint() {
            return Err(Refusal::invalid(text!(
                "The entries changed in the meantime; the searches would not belong together.",
                "Die Einträge haben sich inzwischen geändert; die Suchen gehörten nicht zusammen."
            )));
        }
        let Some(run) = search::start(app, actor, None, Some(*n))?.created.into_iter().next() else { return Ok(()) };
        while app.is_busy_with(&run) {
            if cancel.is_cancelled() {
                app.cancel_about(&run);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let complete = app.state()?.get::<EngineRun>(&run).is_some_and(|r| r.outcome.is_complete());
        // With more freedom a search only gets longer.
        if cancel.is_cancelled() || !complete {
            break;
        }
    }
    Ok(())
}
