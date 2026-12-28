//! Running an engine for a problem: all combinations of open alternatives, side by side, with a clock and a way to stop.

use crate::check::{Violation, violation};
use crate::engine::{End, Engine, Input, Task, Unused};
use crate::graph::Structure;
use crate::lsd::Lsd;
use crate::problem::{Assignment, Combination, Combinations, Problem};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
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
    /// Of these, how many satisfy the whole problem. Structures that differ in the places of double bonds only count once.
    pub kept: u32,
    pub seconds: f64,
    pub message: Option<String>,
    pub input: Input,
    /// Runs with exact statements that took the place of one with weaker ones, because that one did not finish. 0: none.
    #[serde(default)]
    pub exact_runs: u32,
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
        // Such an engine sees the formula only, which is the same for every combination with the same numbers of bonds.
        let (readings, all) = problem.readings();
        let list = readings.into_iter().map(|r| Combination {
            assignment: Assignment { hydrogens: Vec::new(), hybrid: Vec::new() },
            choices: r.choices,
            valences: r.valences,
        });
        Combinations { list: list.collect(), more: !all, ..Combinations::default() }
    };
    let ended = |outcome, message: String| SearchResult {
        skipped: combinations.skipped,
        uncounted: combinations.more,
        seconds: started.elapsed().as_secs_f64(),
        ..SearchResult::without_run(outcome, message)
    };
    // What the engine cannot work on at all is said first: an unknown element also has no combination.
    let none = Assignment { hydrogens: Vec::new(), hybrid: Vec::new() };
    let first = combinations.list.first();
    let settled = first.map_or(std::borrow::Cow::Borrowed(problem), |c| problem.with_valences(&c.valences));
    if let Err(why) = engine.input(&settled, first.map_or(&none, |c| &c.assignment), limits.solutions) {
        return ended(Outcome::Refused, why);
    }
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
                    // From here on the numbers of bonds are no question any more.
                    let problem = &problem.with_valences(&combination.valences);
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
            exact_runs: 0,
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
            self.attempt(folder, counter, found, &mut result);
        }
        result.seconds = started.elapsed().as_secs_f64();
        result
    }

    /// Runs the engine. If it was told less than the problem says and did not finish because of that, runs it once more for
    /// each of the exact problems that make up the whole.
    fn attempt(&self, folder: &Path, counter: &AtomicU32, found: &Mutex<Found>, result: &mut CombinationResult) {
        let parts = if result.input.weakened.is_empty() {
            None
        } else {
            self.engine.split(self.problem, &self.combination.assignment)
        };
        // The second round needs time, too.
        let now = Instant::now();
        let left = self.deadline.saturating_duration_since(now);
        let deadline = if parts.is_some() { now + left / 2 } else { self.deadline };
        let mut kept = Kept::default();
        let end = self.once(self.problem, &result.input, folder, deadline, counter, &mut kept);
        let useless = kept.solutions - kept.assignments;
        // With nothing to remove, the exact statements would find as many.
        let worth = matches!(end, End::TimeLimit) || (matches!(end, End::SolutionLimit) && useless > 0);
        let mut ends = vec![end];
        if let Some(parts) = parts.filter(|_| worth) {
            ends.clear();
            let all = parts.len();
            for (i, part) in parts.iter().enumerate() {
                let now = Instant::now();
                let share = self.deadline.saturating_duration_since(now) / u32::try_from(all - i).unwrap_or(u32::MAX);
                let end = match self.engine.input(part, &self.combination.assignment, self.limits.solutions) {
                    _ if self.cancel.is_cancelled() => End::Cancelled,
                    _ if share.is_zero() => End::TimeLimit,
                    Err(message) => End::Refused(message),
                    Ok(input) => {
                        let folder = folder.join(format!("part-{:02}", i + 1));
                        if let Err(e) = std::fs::create_dir_all(&folder) {
                            End::Failed(e.to_string())
                        } else {
                            self.once(part, &input, &folder, now + share, counter, &mut kept)
                        }
                    }
                };
                let stop = matches!(end, End::Cancelled);
                ends.push(end);
                if stop {
                    break;
                }
            }
            result.exact_runs = u32::try_from(all).unwrap_or(u32::MAX);
        }
        result.solutions = kept.solutions;
        result.kept = kept.assignments;
        counter.store(kept.solutions, Ordering::Relaxed);
        // The worst end decides. A contradiction in one part only says that this part has no solution.
        let told = ends.into_iter().map(|end| match end {
            End::Complete => (Outcome::NoSolution, None),
            End::Contradiction(message) => (Outcome::NoSolution, Some(message)),
            End::SolutionLimit => (Outcome::SolutionLimit, None),
            End::TimeLimit => (Outcome::TimeLimit, None),
            End::Cancelled => (Outcome::Cancelled, None),
            End::Refused(message) => (Outcome::Refused, Some(message)),
            End::Failed(message) => (Outcome::Failed, Some(message)),
        });
        if let Some((outcome, message)) = told.max_by_key(|t| t.0) {
            let complete = outcome == Outcome::NoSolution;
            result.outcome = if complete && kept.assignments > 0 { Outcome::Solutions } else { outcome };
            result.message = message.filter(|_| !(complete && kept.assignments > 0));
        }
        kept.hand_over(found);
    }

    /// One run of the engine; checks and sorts what it lists.
    fn once(
        &self,
        problem: &Problem,
        input: &Input,
        folder: &Path,
        deadline: Instant,
        counter: &AtomicU32,
        kept: &mut Kept,
    ) -> End {
        let task = Task {
            problem,
            assignment: &self.combination.assignment,
            input,
            folder,
            max_solutions: self.limits.solutions,
            deadline,
            cancel: self.cancel,
            found: counter,
        };
        // Always checked against the whole problem, whatever the engine was told.
        self.engine.run(&task, &mut |s| kept.take(self.problem, s))
    }
}

/// What remains of the solutions of an engine.
#[derive(Default)]
struct Kept {
    /// Solutions of the engine.
    solutions: u32,
    /// Of these, the ones that satisfy the problem, each counted once.
    assignments: u32,
    /// By identity, in the order of the engine.
    candidates: BTreeMap<String, Vec<Structure>>,
    /// Pairs of atoms with a bond in the structures kept: other places of the double bonds are no other assignment.
    seen: HashSet<Vec<(usize, usize)>>,
    removed: BTreeMap<Violation, u32>,
}

impl Kept {
    fn take(&mut self, problem: &Problem, s: Structure) {
        self.solutions += 1;
        match violation(problem, &s) {
            Some(v) => *self.removed.entry(v).or_default() += 1,
            None => {
                // Without named atoms the numbers mean nothing, and equal pairs may belong to different structures.
                if !s.assigned || self.seen.insert(s.bonds.iter().map(|b| (b.0, b.1)).collect()) {
                    self.assignments += 1;
                    self.candidates.entry(s.identity()).or_default().push(s);
                }
            }
        }
    }

    fn hand_over(self, found: &Mutex<Found>) {
        let mut found = lock(found);
        for (identity, list) in self.candidates {
            found.candidates.entry(identity).or_default().extend(list);
        }
        for (reason, n) in self.removed {
            *found.removed.entry(reason).or_default() += n;
        }
    }
}
