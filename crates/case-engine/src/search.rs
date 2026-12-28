//! Running LSD for a problem: all combinations of open alternatives, side by side, with a clock and a way to stop.

use crate::check::{Violation, violation};
use crate::graph::Structure;
use crate::lsd;
use crate::problem::{Combination, Problem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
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
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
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
    pub input: lsd::Input,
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
    pub seconds: f64,
    pub message: Option<String>,
}

impl SearchResult {
    pub fn assignments(&self) -> usize {
        self.candidates.iter().map(|c| c.assignments.len()).sum()
    }
}

struct Found {
    /// identity -> assignments
    candidates: BTreeMap<String, Vec<Structure>>,
    removed: BTreeMap<Violation, u32>,
}

/// Searches with LSD. `folder` must exist and be empty; the files of each combination stay there.
///
/// `watch` is called about ten times per second.
pub fn search(
    problem: &Problem,
    program: &Path,
    folder: &Path,
    limits: Limits,
    cancel: &Cancel,
    watch: &(dyn Fn(Progress) + Sync),
) -> SearchResult {
    let started = Instant::now();
    let combinations = problem.combinations(limits.combinations);
    let refused = |outcome, message: String| SearchResult {
        outcome,
        combinations: Vec::new(),
        skipped: combinations.skipped,
        uncounted: combinations.more,
        candidates: Vec::new(),
        removed: Vec::new(),
        seconds: started.elapsed().as_secs_f64(),
        message: Some(message),
    };
    if combinations.list.is_empty() {
        return refused(
            Outcome::Refused,
            "no combination of the alternatives agrees with formula, valences and links".into(),
        );
    }
    if !program.is_file() {
        return refused(Outcome::NotRun, "the engine is missing".into());
    }
    let found = Mutex::new(Found { candidates: BTreeMap::new(), removed: BTreeMap::new() });
    let total = combinations.list.len();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let counters: Vec<AtomicU32> = (0..total).map(|_| AtomicU32::new(0)).collect();
    let results: Mutex<Vec<Option<CombinationResult>>> = Mutex::new(vec![None; total]);
    let deadline = started + limits.time;
    let workers = limits.parallel.clamp(1, total);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(combination) = combinations.list.get(i) else { return };
                    let job = Job { problem, combination, program, deadline, limits, cancel };
                    let result = job.run(&folder.join(format!("{:03}", i + 1)), &counters[i], &found);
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
            std::thread::sleep(Duration::from_millis(if started.elapsed().as_millis() < 500 { 5 } else { 100 }));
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
        message: results.iter().filter(|r| Some(r.outcome) == worst).find_map(|r| r.message.clone()),
        combinations: results,
        skipped: combinations.skipped,
        uncounted: combinations.more,
        candidates: found
            .candidates
            .into_iter()
            .map(|(identity, assignments)| Candidate { identity, assignments })
            .collect(),
        removed: found.removed.into_iter().collect(),
        seconds: started.elapsed().as_secs_f64(),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Job<'a> {
    problem: &'a Problem,
    combination: &'a Combination,
    program: &'a Path,
    deadline: Instant,
    limits: Limits,
    cancel: &'a Cancel,
}

enum Stop {
    No,
    Clock,
    User,
}

const INPUT: &str = "problem.lsd";

impl Job<'_> {
    fn run(&self, folder: &Path, counter: &AtomicU32, found: &Mutex<Found>) -> CombinationResult {
        let started = Instant::now();
        let input = lsd::write(self.problem, &self.combination.assignment, self.limits.solutions.saturating_add(1));
        let mut result = CombinationResult {
            choices: self.combination.choices.clone(),
            outcome: Outcome::NotRun,
            solutions: 0,
            kept: 0,
            seconds: 0.0,
            message: None,
            input,
        };
        if self.cancel.is_cancelled() {
            result.outcome = Outcome::Cancelled;
        } else if Instant::now() >= self.deadline {
            result.outcome = Outcome::TimeLimit;
        } else if let Err(message) = self.attempt(folder, counter, found, &mut result) {
            result.outcome = Outcome::Failed;
            result.message = Some(message);
        }
        result.seconds = started.elapsed().as_secs_f64();
        result
    }

    fn attempt(
        &self,
        folder: &Path,
        counter: &AtomicU32,
        found: &Mutex<Found>,
        result: &mut CombinationResult,
    ) -> Result<(), String> {
        let text = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(folder).map_err(text)?;
        std::fs::write(folder.join(INPUT), result.input.text()).map_err(text)?;
        for (name, content) in &result.input.files {
            std::fs::write(folder.join(name), content).map_err(text)?;
        }
        let mut child = start(self.program, folder).map_err(|e| format!("the engine could not be started: {e}"))?;
        let output =
            [child.stdout.take().map(|s| collect(Box::new(s))), child.stderr.take().map(|s| collect(Box::new(s)))];
        let (stop, status) = self.wait(&mut child, folder, counter);
        let messages: String =
            output.into_iter().flatten().filter_map(|t| t.join().ok()).collect::<Vec<_>>().join("\n");
        let report = lsd::read_report(&messages);
        if let Some(error) = report.error {
            result.outcome = Outcome::Refused;
            result.message = Some(error);
            return Ok(());
        }
        let broken = self.collect_solutions(&folder.join("problem.sol"), found, result);
        counter.store(result.solutions, Ordering::Relaxed);
        result.outcome = match stop {
            Stop::User => Outcome::Cancelled,
            Stop::Clock => Outcome::TimeLimit,
            // One more than wanted was asked for: only then can a complete list be told from one cut short.
            Stop::No if result.solutions > self.limits.solutions => Outcome::SolutionLimit,
            Stop::No => match (broken, report.solutions) {
                // Without a list only an explicit "no solution" counts as none; anything else is a failure.
                (Some(_), Some(0)) => Outcome::NoSolution,
                (Some(message), _) => {
                    return Err(format!("{message}; {} {}", status.unwrap_or_default(), last_words(&messages)));
                }
                (None, _) if result.kept == 0 => Outcome::NoSolution,
                (None, _) => Outcome::Solutions,
            },
        };
        Ok(())
    }

    /// Waits for the end, the clock or the user. First asks LSD to stop, then ends the process.
    fn wait(&self, child: &mut Child, folder: &Path, counter: &AtomicU32) -> (Stop, Option<String>) {
        let mut stop = Stop::No;
        let mut asked: Option<Instant> = None;
        let mut pause = 1;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return (stop, Some(status.to_string())),
                Ok(None) => {}
                Err(e) => return (stop, Some(e.to_string())),
            }
            if asked.is_none() {
                if self.cancel.is_cancelled() {
                    stop = Stop::User;
                } else if Instant::now() >= self.deadline {
                    stop = Stop::Clock;
                }
                if !matches!(stop, Stop::No) {
                    let _ = std::fs::write(folder.join("stoplsd"), "");
                    asked = Some(Instant::now());
                }
            } else if asked.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
                let _ = child.kill();
                let _ = child.wait();
                return (stop, None);
            }
            if let Ok(text) = std::fs::read_to_string(folder.join("solncounter"))
                && let Some(n) = text.split_whitespace().next().and_then(|t| t.parse().ok())
            {
                counter.store(n, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(pause));
            pause = (pause * 2).min(50);
        }
    }

    /// Reads, checks and sorts the solutions. Returns a message if the list is missing or breaks off.
    fn collect_solutions(&self, file: &Path, found: &Mutex<Found>, result: &mut CombinationResult) -> Option<String> {
        let open = match std::fs::File::open(file) {
            Ok(open) => open,
            Err(e) => return Some(format!("no list of solutions: {e}")),
        };
        let (mut solutions, mut kept) = (0u32, 0u32);
        let mut candidates: BTreeMap<String, Vec<Structure>> = BTreeMap::new();
        let mut removed: BTreeMap<Violation, u32> = BTreeMap::new();
        let read = lsd::read_solutions(BufReader::new(open), self.problem, &self.combination.assignment, |s| {
            solutions += 1;
            match violation(self.problem, &s) {
                Some(v) => *removed.entry(v).or_default() += 1,
                None => {
                    kept += 1;
                    candidates.entry(s.identity()).or_default().push(s);
                }
            }
            true
        });
        result.solutions = solutions;
        result.kept = kept;
        let mut found = lock(found);
        for (identity, mut list) in candidates {
            found.candidates.entry(identity).or_default().append(&mut list);
        }
        for (reason, n) in removed {
            *found.removed.entry(reason).or_default() += n;
        }
        read.err()
    }
}

fn start(program: &Path, folder: &Path) -> std::io::Result<Child> {
    // LSD writes next to where it runs, and only if the input is named without a path.
    let mut command = Command::new(absolute(program));
    command.arg(INPUT).current_dir(folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

fn absolute(program: &Path) -> PathBuf {
    std::path::absolute(program).unwrap_or_else(|_| program.to_owned())
}

/// Reads a stream to its end in a thread of its own, keeping only the end of very long output.
fn collect(mut stream: Box<dyn Read + Send>) -> std::thread::JoinHandle<String> {
    const KEEP: usize = 64 * 1024;
    std::thread::spawn(move || {
        let mut kept: Vec<u8> = Vec::new();
        let mut buffer = [0u8; 8192];
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            kept.extend_from_slice(&buffer[..n]);
            if kept.len() > 2 * KEEP {
                kept.drain(..kept.len() - KEEP);
            }
        }
        String::from_utf8_lossy(&kept).into_owned()
    })
}

fn last_words(messages: &str) -> String {
    messages.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(200).collect()
}
