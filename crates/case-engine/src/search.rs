//! Running an engine for a problem: all combinations of open alternatives, side by side, with a clock and a way to stop.

use crate::check::{Violation, violation};
use crate::engine::{End, Engine, Input, Task, Unable, Unused};
use crate::graph::Structure;
use crate::groups::with_groups;
use crate::lsd::Lsd;
use crate::problem::{Assignment, Combination, Combinations, Problem, Statement};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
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
    /// Why the engine could not be given this combination at all.
    #[serde(default)]
    pub unable: Option<Unable>,
    pub input: Input,
    /// Runs for the parts of the problem that took the place of one for the whole, because that one did not finish. 0: none.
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
    /// Entries that exclude each other all by themselves, by id, if the engine found such a contradiction while reading.
    #[serde(default)]
    pub clash: Vec<String>,
    /// Why the engine could not work on the problem, or on some of the combinations.
    #[serde(default)]
    pub unable: Option<Unable>,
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
            clash: Vec::new(),
            unable: None,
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
    let told = |c: &Combination| engine.input(&problem.with_valences(&c.valences), &c.assignment, limits.solutions);
    let unable = if combinations.list.is_empty() {
        let none = Assignment { hydrogens: Vec::new(), hybrid: Vec::new() };
        engine.input(problem, &none, limits.solutions).err()
    } else {
        let mut why = None;
        combinations.list.iter().all(|c| told(c).map_err(|e| why.get_or_insert(e)).is_err()).then_some(why).flatten()
    };
    if let Some(why) = unable {
        return SearchResult { unable: Some(why.clone()), ..ended(Outcome::Refused, why.to_string()) };
    }
    if combinations.list.is_empty() {
        // Whoever stopped looking has not shown that there is none.
        return if combinations.more {
            ended(Outcome::CombinationLimit, "no combination of the alternatives was found within the limit".into())
        } else {
            ended(Outcome::Refused, "no combination of the alternatives agrees with formula, valences and links".into())
        };
    }
    if let Some(why) = engine.unavailable() {
        return ended(Outcome::NotRun, why);
    }
    let found = Mutex::new(Found { candidates: BTreeMap::new(), removed: BTreeMap::new() });
    let total = combinations.list.len();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let tallies: Vec<Tally> = (0..total).map(|_| Tally::default()).collect();
    let permits = Permits::new(limits.parallel);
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
                    let tally = &tallies[i];
                    let job = Job { engine, problem, combination, deadline, limits, cancel, permits: &permits, tally };
                    let result = job.run(&folder.join(format!("{:03}", i + 1)), &found);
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
                solutions: tallies.iter().map(Tally::total).sum(),
                seconds: started.elapsed().as_secs_f64(),
            });
            std::thread::sleep(Duration::from_millis(if started.elapsed().as_millis() < 500 { 2 } else { 100 }));
        }
    });
    let results: Vec<CombinationResult> =
        results.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect();
    let found = found.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    // The worst news decides: one combination cut short makes the whole answer incomplete. One the engine cannot be told of was
    // not searched, which says nothing against the others.
    let counts = |r: &CombinationResult| if r.unable.is_some() { Outcome::CombinationLimit } else { r.outcome };
    let worst = results.iter().map(counts).filter(|o| !o.is_complete()).max();
    let outcome = match worst {
        Some(worst) => worst,
        None if combinations.skipped > 0 || combinations.more => Outcome::CombinationLimit,
        None if found.candidates.is_empty() => Outcome::NoSolution,
        None => Outcome::Solutions,
    };
    let clash = if outcome == Outcome::NoSolution {
        blame(engine, problem, &combinations.list, &results, folder, cancel)
    } else {
        Vec::new()
    };
    SearchResult {
        outcome,
        message: results
            .iter()
            .filter(|r| counts(r) == worst.unwrap_or(outcome))
            .find_map(|r| r.message.clone())
            // A contradiction in one of several combinations is no news.
            .filter(|_| worst.is_some() || total == 1),
        unable: results.iter().find_map(|r| r.unable.clone()),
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
        clash,
        seconds: started.elapsed().as_secs_f64(),
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Entries that exclude each other all by themselves, if the engine found that while reading and says about what.
///
/// Its words are a hint only. The entries are named if the engine, told nothing else, finds them contradictory for every
/// combination of the alternatives, and if none of them could be left out.
fn blame(
    engine: &dyn Engine,
    problem: &Problem,
    combinations: &[Combination],
    results: &[CombinationResult],
    folder: &Path,
    cancel: &Cancel,
) -> Vec<String> {
    let Some(words) = results.first().and_then(|r| r.message.as_ref()).filter(|_| results.len() == combinations.len())
    else {
        return Vec::new();
    };
    let tried = AtomicUsize::new(0);
    let contradict = |entries: &[Statement]| {
        let (numbers, others): (Vec<Statement>, Vec<Statement>) = problem
            .statements()
            .into_iter()
            .filter(|s| !entries.contains(s))
            .partition(|s| matches!(s, Statement::Valence { .. }));
        let without = |p: Problem, list: &[Statement]| list.iter().fold(p, |p, s| p.without(s));
        let only = Problem { long_range: 0, ..without(problem.clone(), &others) };
        // Without the usual number of bonds there are more ways to read the atoms, and all of them have to fail.
        let open = (!numbers.is_empty()).then(|| {
            let open = without(only.clone(), &numbers);
            let all = open.combinations(MOST_READINGS);
            (open, all)
        });
        let (only, combinations) = match &open {
            Some((_, all)) if all.skipped > 0 || all.more => return false,
            Some((open, all)) => (open, &all.list[..]),
            None => (&only, combinations),
        };
        combinations.iter().all(|combination| {
            let only = &only.with_valences(&combination.valences);
            let folder = folder.join(format!("blame-{}", tried.fetch_add(1, Ordering::Relaxed)));
            let Ok(input) = engine.input(only, &combination.assignment, 1) else { return false };
            let task = Task {
                problem: only,
                assignment: &combination.assignment,
                input: &input,
                folder: &folder,
                max_solutions: 1,
                // What contradicts itself is found while reading; whoever starts to search has found nothing.
                deadline: Instant::now() + Duration::from_millis(200),
                cancel,
                found: &AtomicU32::new(0),
            };
            std::fs::create_dir_all(&folder).is_ok() && matches!(engine.run(&task, &mut |_| {}), End::Contradiction(_))
        })
    };
    let named = engine.blamed(problem, words);
    if named.is_empty() || named.len() > 6 {
        return Vec::new();
    }
    // A number of bonds nobody has stated may be what is wrong: with three neighbours sulfur is no thioether.
    let mut entries = problem.statements();
    entries.retain(|s| matches!(s, Statement::Valence { .. }));
    entries.extend(named);
    if !contradict(&entries) {
        return Vec::new();
    }
    let mut i = 0;
    while i < entries.len() {
        let mut fewer = entries.clone();
        fewer.remove(i);
        if contradict(&fewer) {
            entries = fewer;
        } else {
            i += 1;
        }
    }
    entries.iter().map(ToString::to_string).collect()
}

/// More ways to read the atoms than this are not gone through to find out what is to blame.
const MOST_READINGS: usize = 24;

/// For a problem as a whole that could be split. Measured on 2026-12-28 with LSD: with one long coupling somewhere the example
/// takes 0.02 s, a natural product of 25 heavy atoms more than ten minutes, its parts one after the other 15 s. With a proton on
/// one of two atoms the parts together never took over a tenth longer than the whole and mostly less, down to half, whenever the
/// whole took over a second.
const ATTEMPT: Duration = Duration::from_secs(2);

/// Lets only so many engine processes work at the same time, however many threads wait for one.
struct Permits {
    free: Mutex<usize>,
    freed: Condvar,
}

impl Permits {
    fn new(most: usize) -> Self {
        Self { free: Mutex::new(most.max(1)), freed: Condvar::new() }
    }

    /// Waits for a turn; `None` if the time is up or the search was cancelled before.
    fn take(&self, deadline: Instant, cancel: &Cancel) -> Option<Permit<'_>> {
        let mut free = lock(&self.free);
        while *free == 0 {
            if cancel.is_cancelled() || Instant::now() >= deadline {
                return None;
            }
            let waited = self.freed.wait_timeout(free, Duration::from_millis(20));
            free = waited.unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
        *free -= 1;
        Some(Permit(self))
    }
}

struct Permit<'a>(&'a Permits);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        *lock(&self.0.free) += 1;
        self.0.freed.notify_one();
    }
}

/// Solutions so far of all runs for one combination.
#[derive(Default)]
struct Tally(Mutex<Vec<Arc<AtomicU32>>>);

impl Tally {
    fn another(&self) -> Arc<AtomicU32> {
        let counter = Arc::new(AtomicU32::new(0));
        lock(&self.0).push(Arc::clone(&counter));
        counter
    }

    fn total(&self) -> u32 {
        lock(&self.0).iter().map(|c| c.load(Ordering::Relaxed)).sum()
    }

    fn settle(&self, solutions: u32) {
        *lock(&self.0) = vec![Arc::new(AtomicU32::new(solutions))];
    }
}

/// What came of a problem or of one of its parts.
struct Solved {
    kept: Kept,
    end: End,
    /// Runs for parts; 0 if the problem was not split.
    runs: u32,
}

struct Job<'a> {
    engine: &'a dyn Engine,
    problem: &'a Problem,
    combination: &'a Combination,
    deadline: Instant,
    limits: Limits,
    cancel: &'a Cancel,
    permits: &'a Permits,
    tally: &'a Tally,
}

impl Job<'_> {
    fn run(&self, folder: &Path, found: &Mutex<Found>) -> CombinationResult {
        let started = Instant::now();
        let mut result = CombinationResult {
            choices: self.combination.choices.clone(),
            outcome: Outcome::NotRun,
            solutions: 0,
            kept: 0,
            seconds: 0.0,
            message: None,
            unable: None,
            input: Input::default(),
            exact_runs: 0,
        };
        match self.engine.input(self.problem, &self.combination.assignment, self.limits.solutions) {
            Ok(input) => result.input = input,
            Err(why) => {
                result.outcome = Outcome::Refused;
                result.message = Some(why.to_string());
                result.unable = Some(why);
                return result;
            }
        }
        let solved = self.solve(self.problem, &result.input, folder, self.deadline);
        let (outcome, message) = match solved.end {
            End::Complete => (Outcome::NoSolution, None),
            End::Contradiction(message) => (Outcome::NoSolution, Some(message)),
            End::SolutionLimit => (Outcome::SolutionLimit, None),
            End::TimeLimit => (Outcome::TimeLimit, None),
            End::Cancelled => (Outcome::Cancelled, None),
            End::Refused(message) => (Outcome::Refused, Some(message)),
            End::Failed(message) => (Outcome::Failed, Some(message)),
        };
        let something = outcome == Outcome::NoSolution && solved.kept.assignments > 0;
        result.outcome = if something { Outcome::Solutions } else { outcome };
        result.message = message.filter(|_| !something);
        result.exact_runs = solved.runs;
        result.solutions = solved.kept.solutions;
        result.kept = solved.kept.assignments;
        self.tally.settle(solved.kept.solutions);
        solved.kept.hand_over(found);
        result.seconds = started.elapsed().as_secs_f64();
        result
    }

    /// Runs the engine. If it was told less than the problem says and did not finish because of that, solves the parts the
    /// problem falls into instead.
    fn solve(&self, problem: &Problem, input: &Input, folder: &Path, deadline: Instant) -> Solved {
        let told_less = !input.weakened.is_empty() || problem.long_range > 0;
        let parts = if told_less { self.engine.split(problem, &self.combination.assignment) } else { None };
        let now = Instant::now();
        let left = deadline.saturating_duration_since(now);
        // Everything at once is worth a try, no more: what takes longer goes faster in parts.
        let first = if parts.is_some() { now + (left / 5).min(ATTEMPT) } else { deadline };
        let (kept, end) = self.once(problem, input, folder, first);
        // With nothing to remove, the parts would find as many.
        let useless = kept.solutions - kept.assignments;
        let worth = matches!(end, End::TimeLimit) || (matches!(end, End::SolutionLimit) && useless > 0);
        match parts {
            Some(parts) if worth && Instant::now() < deadline => self.in_parts(&parts, kept, folder, deadline),
            _ => Solved { kept, end, runs: 0 },
        }
    }

    /// Solves all parts, several at a time. Each gets its share of the time that is left. Whatever quick ones leave over goes
    /// to the ones that were not done in their share: they start again with more, until all are done or the time is up.
    fn in_parts(&self, parts: &[Problem], whole: Kept, folder: &Path, deadline: Instant) -> Solved {
        let solved: Vec<Mutex<Option<Solved>>> = parts.iter().map(|_| Mutex::new(None)).collect();
        let mut open: Vec<usize> = (0..parts.len()).collect();
        let mut round = 1;
        while !open.is_empty() && !self.cancel.is_cancelled() && Instant::now() < deadline {
            let workers = self.limits.parallel.clamp(1, open.len());
            let next = AtomicUsize::new(0);
            let unfinished = Mutex::new(Vec::new());
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| {
                        loop {
                            let turn = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&i) = open.get(turn) else { return };
                            let now = Instant::now();
                            let left = deadline.saturating_duration_since(now);
                            let waiting = open.len() - turn;
                            let share = left.mul_f64((workers as f64 / waiting as f64).min(1.0));
                            let folder = folder.join(format!("part-{:03}-{round}", i + 1));
                            let part = self.part(&parts[i], &folder, now + share);
                            if matches!(part.end, End::TimeLimit) {
                                lock(&unfinished).push(i);
                            }
                            // A longer run lists what a shorter one did and more, except when the machine was busier.
                            let mut place = lock(&solved[i]);
                            if place.as_ref().is_none_or(|old| old.kept.solutions <= part.kept.solutions) {
                                *place = Some(part);
                            }
                        }
                    });
                }
            });
            open = unfinished.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
            open.sort_unstable();
            round += 1;
        }
        let mut all = Solved { kept: whole, end: End::Complete, runs: 0 };
        for part in solved {
            let part = part.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
            let missed = || Solved {
                kept: Kept::default(),
                end: if self.cancel.is_cancelled() { End::Cancelled } else { End::TimeLimit },
                runs: 1,
            };
            let part = part.unwrap_or_else(missed);
            all.kept.absorb(part.kept);
            all.runs += part.runs.max(1);
            // The worst end decides. A contradiction in a part only says that this part has no solution.
            all.end = std::cmp::max_by_key(all.end, part.end, rank);
        }
        all
    }

    fn part(&self, problem: &Problem, folder: &Path, deadline: Instant) -> Solved {
        let nothing = |end| Solved { kept: Kept::default(), end, runs: 0 };
        match self.engine.input(problem, &self.combination.assignment, self.limits.solutions) {
            Ok(input) => {
                let mut solved = self.solve(problem, &input, folder, deadline);
                // The engine took the whole. If it cannot read a part, that is our fault and not that of the entries.
                if let End::Refused(message) = solved.end {
                    solved.end = End::Failed(message);
                }
                solved
            }
            Err(why) => nothing(End::Failed(why.to_string())),
        }
    }

    /// One run of the engine; checks and sorts what it lists.
    fn once(&self, problem: &Problem, input: &Input, folder: &Path, deadline: Instant) -> (Kept, End) {
        let mut kept = Kept::default();
        let Some(_permit) = self.permits.take(deadline, self.cancel) else {
            return (kept, if self.cancel.is_cancelled() { End::Cancelled } else { End::TimeLimit });
        };
        if self.cancel.is_cancelled() {
            return (kept, End::Cancelled);
        }
        if Instant::now() >= deadline {
            return (kept, End::TimeLimit);
        }
        if let Err(e) = std::fs::create_dir_all(folder) {
            return (kept, End::Failed(e.to_string()));
        }
        let task = Task {
            problem,
            assignment: &self.combination.assignment,
            input,
            folder,
            max_solutions: self.limits.solutions,
            deadline,
            cancel: self.cancel,
            found: &self.tally.another(),
        };
        // Always checked against the whole problem, whatever the engine was told.
        let end = self.engine.run(&task, &mut |s| kept.take(self.problem, s));
        (kept, end)
    }
}

/// How bad an end is for the whole.
fn rank(end: &End) -> u8 {
    match end {
        End::Complete => 0,
        End::Contradiction(_) => 1,
        End::SolutionLimit => 2,
        End::TimeLimit => 3,
        End::Cancelled => 4,
        End::Refused(_) => 5,
        End::Failed(_) => 6,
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
                // Shown as a sulfoximine, not as the ylide that is the same compound.
                let placed = match with_groups(&s) {
                    Ok(Cow::Owned(placed)) => Some(placed),
                    _ => None,
                };
                self.keep(placed.unwrap_or(s), None);
            }
        }
    }

    fn keep(&mut self, s: Structure, identity: Option<&str>) {
        // Without named atoms the numbers mean nothing, and equal pairs may belong to different structures.
        if !s.assigned || self.seen.insert(s.bonds.iter().map(|b| (b.0, b.1)).collect()) {
            self.assignments += 1;
            let identity = identity.map_or_else(|| s.identity(), str::to_owned);
            self.candidates.entry(identity).or_default().push(s);
        }
    }

    /// Adds what another run found; a solution of both counts once.
    fn absorb(&mut self, other: Self) {
        self.solutions += other.solutions;
        for (reason, n) in other.removed {
            *self.removed.entry(reason).or_default() += n;
        }
        for (identity, list) in other.candidates {
            for s in list {
                self.keep(s, Some(&identity));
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
