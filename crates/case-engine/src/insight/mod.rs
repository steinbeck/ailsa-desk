//! Questions about a problem and its solutions: what a doubtful statement changes, why nothing fits, what separates the
//! candidates, which measurement would help.
//!
//! Everything here is counting. The functions return facts with the ids they rest on, in a fixed order, and leave the
//! judgement to people or to the AI. A number from a search that did not finish is never passed on as a complete one:
//! each comes with its [`Outcome`].
//!
//! Two properties of the search make this cheap:
//! - A search lists **all** structures with **all** assignments. The solutions of a problem with one more statement are
//!   therefore those of the weaker problem that satisfy the statement; no second run is needed.
//! - An engine with strong constraints ends within milliseconds, with weak ones it may take minutes. So the runs stay
//!   close to the full problem wherever there is a choice.

mod assumptions;
mod common;
mod compare;
mod conflict;
mod exchange;
mod hypothesis;
mod obstacles;
mod stability;
mod support;
mod what_if;

pub use assumptions::{Carried, assumptions};
pub use common::{Changeable, Common, CommonBond, Evidence, RingProfile, common, next_evidence};
pub use compare::{BondRow, Comparison, LinkRow, compare};
pub use conflict::{Answer, Conflict, ConflictOptions, Core, Group, GroupAnswer, Listed, conflict};
pub use exchange::Changed;
pub use hypothesis::{Against, Difference, Hypothesis, Objection, Verdict, hypothesis};
pub use obstacles::{Obstacle, obstacles};
pub use stability::{Added, Stage, stability};
pub use support::{AtomSupport, BondSupport, Expected, Support, support};
pub use what_if::{Count, Reading, ReadingCount, WhatIf, what_if};

use crate::check::violation;
use crate::engine::Engine;
use crate::problem::Problem;
use crate::search::{Cancel, Limits, Outcome, SearchResult, explore, lock};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Where and with what the searches behind a question run.
pub struct Lab<'a> {
    pub engine: &'a dyn Engine,
    /// An existing folder. Each run gets a folder in it and removes it afterwards.
    pub folder: &'a Path,
    /// `time` holds for all runs of a question together, `parallel` for all engine processes at the same time.
    pub limits: Limits,
    pub cancel: &'a Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InsightError {
    #[error("the problem has no link “{0}”")]
    UnknownLink(String),
    #[error("{0} does not say which atom is which")]
    AtomsNotAssigned(&'static str),
}

/// A question at work: counts runs and time.
struct Bench<'a> {
    lab: &'a Lab<'a>,
    started: Instant,
    runs: AtomicUsize,
}

impl<'a> Bench<'a> {
    fn open(lab: &'a Lab<'a>) -> Result<Self, InsightError> {
        if !lab.engine.abilities().assigns_atoms {
            return Err(InsightError::AtomsNotAssigned(lab.engine.name()));
        }
        Ok(Self { lab, started: Instant::now(), runs: AtomicUsize::new(0) })
    }

    fn remaining(&self) -> Duration {
        self.lab.limits.time.saturating_sub(self.started.elapsed())
    }

    fn runs(&self) -> usize {
        self.runs.load(Ordering::Relaxed)
    }

    /// The part of the remaining time one of `open` runs may take if all are to have a turn.
    fn share(&self, open: usize) -> Duration {
        let turns = open.div_ceil(self.lab.limits.parallel.max(1)).max(1);
        self.remaining() / u32::try_from(turns).unwrap_or(u32::MAX)
    }

    fn search(&self, problem: &Problem, limits: Limits, first_only: bool) -> SearchResult {
        // The question may have been stopped while this run waited for its turn.
        if self.lab.cancel.is_cancelled() {
            return SearchResult::without_run(Outcome::Cancelled, "cancelled");
        }
        if self.remaining().is_zero() {
            return SearchResult::without_run(Outcome::TimeLimit, "no time left");
        }
        let number = self.runs.fetch_add(1, Ordering::Relaxed);
        let folder = self.lab.folder.join(format!("run-{number:04}"));
        if let Err(e) = std::fs::create_dir_all(&folder) {
            return SearchResult::without_run(Outcome::Failed, format!("no room for the files of the engine: {e}"));
        }
        let limits = Limits { time: limits.time.min(self.remaining()), ..limits };
        let result = explore(self.lab.engine, problem, &folder, limits, self.lab.cancel, &|_| {}, first_only);
        let _ = std::fs::remove_dir_all(&folder);
        result
    }

    /// Works on all items, several at the same time, and returns the results in the order of the items. `f` gets the
    /// position, the item and the limits for its run, with a fair share of time and processes.
    fn each<T: Sync, R: Send>(&self, items: &[T], f: impl Fn(usize, &T, Limits) -> R + Sync) -> Vec<R> {
        if items.is_empty() {
            return Vec::new();
        }
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<Option<R>>> = Mutex::new(items.iter().map(|_| None).collect());
        let limits = self.lab.limits;
        let workers = limits.parallel.clamp(1, items.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { return };
                        let limits =
                            Limits { time: self.share(items.len() - i), parallel: limits.parallel / workers, ..limits };
                        let result = f(i, item, limits);
                        lock(&results)[i] = Some(result);
                    }
                });
            }
        });
        results.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect()
    }
}

/// Structures and assignments of a finished search that also satisfy `problem`, a problem with more statements.
fn kept_by(problem: &Problem, weaker: &SearchResult) -> Count {
    let mut count = Count { derived: true, ..Count::of(weaker) };
    count.assignments = 0;
    count.candidates.clear();
    for candidate in &weaker.candidates {
        let kept = candidate.assignments.iter().filter(|s| violation(problem, s).is_none()).count();
        if kept > 0 {
            count.assignments += kept;
            count.candidates.push(candidate.identity.clone());
        }
    }
    count.structures = count.candidates.len();
    count.outcome = if count.structures == 0 { Outcome::NoSolution } else { Outcome::Solutions };
    count
}
