//! Running an engine for a problem: all combinations of open alternatives, side by side, with a clock and a way to stop.

use crate::check::{Violation, violation};
use crate::engine::{End, Engine, Input, Task, Unused};
use crate::graph::Structure;
use crate::lsd::Lsd;
use crate::problem::{Assignment, Combination, Combinations, Problem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How a search ended. Nothing maps an incomplete search to "no solution".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The search was complete and nothing fits.
    NoSolution,
    /// The search was complete; these are all structures that fit.
    Solutions,
    /// Not every combination of the open alternatives was searched.
    CombinationLimit,
    /// Stopped at the largest number of solutions.
    SolutionLimit,
    /// Stopped by the clock.
    TimeLimit,
    Cancelled,
    /// The input was rejected, by the check before the start or by the engine.
    Refused,
    /// The engine crashed or left something unreadable.
    Failed,
    NotRun,
}

impl Outcome {
    pub fn is_complete(self) -> bool {
        matches!(self, Self::NoSolution | Self::Solutions)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// For the whole search, not for each combination.
    pub time: Duration,
    /// Solutions of the engine per combination, assignments counted separately.
    pub solutions: u32,
    pub combinations: usize,
    /// Engine processes at the same time.
    pub parallel: usize,
}

/// Shared flag to stop a search from another thread.
#[derive(Debug, Clone, Default)]
pub struct Cancel {
    flag: Arc<AtomicBool>,
    above: Option<Arc<Cancel>>,
}

impl Cancel {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Relaxed) || self.above.as_ref().is_some_and(|a| a.is_cancelled())
    }
    /// A flag that is also set by this one, but not the other way round.
    pub fn below(&self) -> Self {
        Self { flag: Arc::default(), above: Some(Arc::new(self.clone())) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub combinations_done: usize,
    pub combinations: usize,
    /// Solutions of the engine so far, before the check.
    pub solutions: u32,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombinationResult {
    pub choices: Vec<String>,
    pub outcome: Outcome,
    /// Solutions of the engine.
    pub solutions: u32,
    /// Of these, how many satisfy the whole problem.
    pub kept: u32,
    pub seconds: f64,
    pub message: Option<String>,
    pub input: Input,
}

/// One constitution with all assignments of the signals that fit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub identity: String,
    pub assignments: Vec<Structure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    pub outcome: Outcome,
    pub combinations: Vec<CombinationResult>,
    pub skipped: u32,
    /// The combinations were too many to count.
    pub uncounted: bool,
    pub candidates: Vec<Candidate>,
    /// Solutions of the engine that the check removed, by reason.
    pub removed: Vec<(Violation, u32)>,
    /// Parts of the problem the engine did not use, with a note whether the check covers them.
    #[serde(default)]
    pub unused: Vec<Unused>,
    pub seconds: f64,
    pub message: Option<String>,
}

impl SearchResult {
    /// A search that ended before an engine was started.
    pub fn without_run(outcome: Outcome, message: impl Into<String>) -> Self {
        Self {
            outcome,
            combinations: Vec::new(),
            skipped: 0,
            uncounted: false,
            candidates: Vec::new(),
            removed: Vec::new(),
            unused: Vec::new(),
            seconds: 0.0,
            message: Some(message.into()),
        }
    }

    pub fn assignments(&self) -> usize {
        self.candidates.iter().map(|c| c.assignments.len()).sum()
    }
}

struct Found {
    /// identity -> assignments
    candidates: BTreeMap<String, Vec<Structure>>,
    removed: BTreeMap<Violation, u32>,
}

/// Searches with LSD. See [`search_with`].
pub fn search(
    problem: &Problem,
    program: &Path,
    folder: &Path,
    limits: Limits,
    cancel: &Cancel,
    watch: &(dyn Fn(Progress) + Sync),
) -> SearchResult {
    search_with(&Lsd::new(program), problem, folder, limits, cancel, watch)
}

/// Searches with any engine. `folder` must exist and be empty; the files of each combination stay there.
///
/// `watch` is called about ten times per second.
pub fn search_with(
    engine: &dyn Engine,
    problem: &Problem,
    folder: &Path,
    limits: Limits,
    cancel: &Cancel,
    watch: &(dyn Fn(Progress) + Sync),
) -> SearchResult {
    explore(engine, problem, folder, limits, cancel, watch, false)
}

/// With `first_only`, all other combinations are stopped as soon as one has a structure that fits.
pub(crate) fn explore(
    engine: &dyn Engine,
    problem: &Problem,
    folder: &Path,
    limits: Limits,
    cancel: &Cancel,
    watch: &(dyn Fn(Progress) + Sync),
    first_only: bool,
) -> SearchResult {
    let started = Instant::now();
    let abilities = engine.abilities();
    let combinations = if abilities.assigns_atoms {
        problem.combinations(limits.combinations)
    } else {
        // Such an engine sees the formula only, which is the same for every combination.
        let open = Assignment { hydrogens: Vec::new(), hybrid: Vec::new() };
        Combinations { list: vec![Combination { assignment: open, choices: Vec::new() }], ..Combinations::default() }
    };
    let ended = |outcome, message: String| SearchResult {
        skipped: combinations.skipped,
        uncounted: combinations.more,
        seconds: started.elapsed().as_secs_f64(),
        ..SearchResult::without_run(outcome, message)
    };
    if combinations.list.is_empty() {
        return ended(
            Outcome::Refused,
            "no combination of the alternatives agrees with formula, valences and links".into(),
        );
    }
    if let Some(why) = engine.unavailable() {
        return ended(Outcome::NotRun, why);
    }
    let found = Mutex::new(Found { candidates: BTreeMap::new(), removed: BTreeMap::new() });
    let total = combinations.list.len();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let counters: Vec<AtomicU32> = (0..total).map(|_| AtomicU32::new(0)).collect();
    let results: Mutex<Vec<Option<CombinationResult>>> = Mutex::new(vec![None; total]);
    let deadline = started + limits.time;
    let workers = limits.parallel.clamp(1, total);
    let cancel = &cancel.below();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(combination) = combinations.list.get(i) else { return };
                    let job = Job { engine, problem, combination, deadline, limits, cancel };
                    let result = job.run(&folder.join(format!("{:03}", i + 1)), &counters[i], &found);
                    if first_only && result.kept > 0 {
                        cancel.cancel();
                    }
                    if let Some(slot) = lock(&results).get_mut(i) {
                        *slot = Some(result);
                    }
                    done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        while done.load(Ordering::Relaxed) < total {
            watch(Progress {
                combinations_done: done.load(Ordering::Relaxed),
                combinations: total,
                solutions: counters.iter().map(|c| c.load(Ordering::Relaxed)).sum(),
                seconds: started.elapsed().as_secs_f64(),
            });
            std::thread::sleep(Duration::from_millis(if started.elapsed().as_millis() < 500 { 2 } else { 100 }));
        }
    });
    let results: Vec<CombinationResult> =
        results.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect();
    let found = found.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    // The worst news decides: one combination cut short makes the whole answer incomplete.
    let worst = results.iter().map(|r| r.outcome).filter(|o| !o.is_complete()).max();
    let outcome = match worst {
        Some(worst) => worst,
        None if combinations.skipped > 0 || combinations.more => Outcome::CombinationLimit,
        None if found.candidates.is_empty() => Outcome::NoSolution,
        None => Outcome::Solutions,
    };
    SearchResult {
        outcome,
        message: results
            .iter()
            .filter(|r| r.outcome == worst.unwrap_or(outcome))
            .find_map(|r| r.message.clone())
            // A contradiction in one of several combinations is no news.
            .filter(|_| worst.is_some() || total == 1),
        combinations: results,
        skipped: combinations.skipped,
        uncounted: combinations.more,
        candidates: found
            .candidates
            .into_iter()
            .map(|(identity, assignments)| Candidate { identity, assignments })
            .collect(),
        removed: found.removed.into_iter().collect(),
        unused: abilities.unused(problem),
        seconds: started.elapsed().as_secs_f64(),
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Job<'a> {
    engine: &'a dyn Engine,
    problem: &'a Problem,
    combination: &'a Combination,
    deadline: Instant,
    limits: Limits,
    cancel: &'a Cancel,
}

impl Job<'_> {
    fn run(&self, folder: &Path, counter: &AtomicU32, found: &Mutex<Found>) -> CombinationResult {
        let started = Instant::now();
        let assignment = &self.combination.assignment;
        let mut result = CombinationResult {
            choices: self.combination.choices.clone(),
            outcome: Outcome::NotRun,
            solutions: 0,
            kept: 0,
            seconds: 0.0,
            message: None,
            input: Input::default(),
        };
        match self.engine.input(self.problem, assignment, self.limits.solutions) {
            Ok(input) => result.input = input,
            Err(message) => {
                result.outcome = Outcome::Refused;
                result.message = Some(message);
                return result;
            }
        }
        if self.cancel.is_cancelled() {
            result.outcome = Outcome::Cancelled;
        } else if Instant::now() >= self.deadline {
            result.outcome = Outcome::TimeLimit;
        } else if let Err(e) = std::fs::create_dir_all(folder) {
            result.outcome = Outcome::Failed;
            result.message = Some(e.to_string());
        } else {
            let input = std::mem::take(&mut result.input);
            let task = Task {
                problem: self.problem,
                assignment,
                input: &input,
                folder,
                max_solutions: self.limits.solutions,
                deadline: self.deadline,
                cancel: self.cancel,
                found: counter,
            };
            self.collect(&task, found, &mut result);
            result.input = input;
        }
        result.seconds = started.elapsed().as_secs_f64();
        result
    }

    /// Runs the engine, checks and sorts what it lists.
    fn collect(&self, task: &Task<'_>, found: &Mutex<Found>, result: &mut CombinationResult) {
        let (mut solutions, mut kept) = (0u32, 0u32);
        let mut candidates: BTreeMap<String, Vec<Structure>> = BTreeMap::new();
        let mut removed: BTreeMap<Violation, u32> = BTreeMap::new();
        let end = self.engine.run(task, &mut |s| {
            solutions += 1;
            match violation(self.problem, &s) {
                Some(v) => *removed.entry(v).or_default() += 1,
                None => {
                    kept += 1;
                    candidates.entry(s.identity()).or_default().push(s);
                }
            }
        });
        result.solutions = solutions;
        result.kept = kept;
        (result.outcome, result.message) = match end {
            End::Complete if kept == 0 => (Outcome::NoSolution, None),
            End::Complete => (Outcome::Solutions, None),
            End::SolutionLimit => (Outcome::SolutionLimit, None),
            End::TimeLimit => (Outcome::TimeLimit, None),
            End::Cancelled => (Outcome::Cancelled, None),
            End::Contradiction(message) => (Outcome::NoSolution, Some(message)),
            End::Refused(message) => (Outcome::Refused, Some(message)),
            End::Failed(message) => (Outcome::Failed, Some(message)),
        };
        let mut found = lock(found);
        for (identity, mut list) in candidates {
            found.candidates.entry(identity).or_default().append(&mut list);
        }
        for (reason, n) in removed {
            *found.removed.entry(reason).or_default() += n;
        }
    }
}
