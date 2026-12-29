//! One run of LSD: write the files, start, watch the clock, read the list.

use super::by_hand::refuse_harm;
use super::input::{MOST_COMMANDS, cannot_tell_apart, impossible_atom, unknown_atom};
use super::split::split;
use super::{blamed, read_report, read_solutions, write};
use crate::engine::{Abilities, End, Engine, Input, MISSING, Part, Task, Unable};
use crate::graph::Structure;
use crate::problem::{Assignment, Problem, Statement};
use crate::process;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const INPUT: &str = "problem.lsd";
const SOLUTIONS: &str = "problem.sol";
/// The list is written by then, and reading it takes about as long as writing it. What was found in time is still taken over, but not
/// for much longer than somebody asked for.
const READING: Duration = Duration::from_millis(1500);
/// The same for somebody who pressed "Stop" and waits.
const READING_STOPPED: Duration = Duration::from_millis(400);

/// LSD at a place on the disk.
#[derive(Debug, Clone)]
pub struct Lsd {
    program: PathBuf,
}

impl Lsd {
    pub fn new(program: &Path) -> Self {
        Self { program: program.to_owned() }
    }

    fn attempt(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> Result<End, String> {
        let text = |e: std::io::Error| e.to_string();
        std::fs::write(task.folder.join(INPUT), task.input.text()).map_err(text)?;
        for (name, content) in &task.input.files {
            std::fs::write(task.folder.join(name), content).map_err(text)?;
        }
        // LSD writes next to where it runs, and only if the input is named without a path.
        let mut child = process::start(&self.program, &[INPUT], task.folder)
            .map_err(|e| format!("the engine could not be started: {e}"))?;
        let output = [child.stdout.take().map(process::collect), child.stderr.take().map(process::collect)];
        let (stop, status) = wait(&mut child, task);
        let messages: String =
            output.into_iter().flatten().filter_map(|t| t.join().ok()).collect::<Vec<_>>().join("\n");
        let report = read_report(&messages);
        if let Some(error) = report.error {
            return Ok(if report.contradiction { End::Contradiction(error) } else { End::Refused(error) });
        }
        let mut solutions = 0u32;
        let (ended, mut cut) = (Instant::now(), None);
        let list = std::fs::File::open(task.folder.join(SOLUTIONS)).map_err(|e| format!("no list of solutions: {e}"));
        let broken = list
            .and_then(|list| {
                read_solutions(BufReader::new(list), task.problem, task.assignment, |s| {
                    solutions += 1;
                    take(s);
                    cut = if task.cancel.is_cancelled() {
                        (ended.elapsed() > READING_STOPPED).then_some(End::Cancelled)
                    } else {
                        (Instant::now() > task.deadline.max(ended) + READING).then_some(End::TimeLimit)
                    };
                    cut.is_none()
                })
            })
            .err();
        task.found.store(solutions, Ordering::Relaxed);
        // The rest of the list is unknown, so the search is incomplete even if LSD came to its end.
        Ok(match stop.or(cut) {
            Some(end) => end,
            None if solutions > task.max_solutions => End::SolutionLimit,
            None => match (broken, report.solutions) {
                // Without a list only an explicit "no solution" counts as none; anything else is a failure.
                (None, _) | (Some(_), Some(0)) => End::Complete,
                (Some(message), _) => {
                    let status = status.unwrap_or_default();
                    return Err(format!("{message}; {status} {}", process::last_words(&messages)));
                }
            },
        })
    }
}

impl Engine for Lsd {
    fn name(&self) -> &'static str {
        "LSD"
    }

    fn abilities(&self) -> Abilities {
        Abilities { assigns_atoms: true, uses: Part::ALL.to_vec() }
    }

    fn unavailable(&self) -> Option<String> {
        (!self.program.is_file()).then(|| MISSING.into())
    }

    fn input(&self, problem: &Problem, assignment: &Assignment, max_solutions: u32) -> Result<Input, Unable> {
        if let Some(why) = unknown_atom(problem).or_else(|| impossible_atom(problem, assignment)) {
            return Err(why);
        }
        if let Some(why) = cannot_tell_apart(problem, assignment) {
            return Err(why);
        }
        // Lines added by hand are read by LSD like the others.
        refuse_harm(&problem.extra_lsd).map_err(|e| e.to_string())?;
        // One more than wanted: only then can a complete list be told from one cut short.
        let input = write(problem, assignment, max_solutions.saturating_add(1));
        let has = input.lines.iter().filter(|l| !l.text.starts_with(';')).count();
        if has > MOST_COMMANDS {
            return Err(Unable::TooManyStatements { most: MOST_COMMANDS, has });
        }
        Ok(input)
    }

    fn split(&self, problem: &Problem, assignment: &Assignment) -> Option<Vec<Problem>> {
        split(problem, assignment)
    }

    fn blamed(&self, problem: &Problem, words: &str) -> Vec<Statement> {
        blamed(problem, words)
    }

    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End {
        self.attempt(task, take).unwrap_or_else(End::Failed)
    }
}

/// Waits for the end, the clock or the user. First asks LSD to stop, then ends the process.
fn wait(child: &mut Child, task: &Task<'_>) -> (Option<End>, Option<String>) {
    let mut stop = None;
    let mut asked: Option<Instant> = None;
    let mut pause = 1;
    // Of this run alone: the shared number may still be that of the run before.
    let mut own = 0u32;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (stop, Some(status.to_string())),
            Ok(None) => {}
            Err(e) => return (stop, Some(e.to_string())),
        }
        if let Some(asked) = asked {
            if asked.elapsed() > Duration::from_millis(700) {
                process::end(child);
                return (stop, None);
            }
        } else {
            if task.cancel.is_cancelled() {
                stop = Some(End::Cancelled);
            } else if Instant::now() >= task.deadline {
                stop = Some(End::TimeLimit);
            } else if own > task.max_solutions {
                // An input written by hand may have no MAXS; its list would fill the disk.
                stop = Some(End::SolutionLimit);
            }
            if stop.is_some() {
                let _ = std::fs::write(task.folder.join("stoplsd"), "");
                asked = Some(Instant::now());
            }
        }
        if let Ok(text) = std::fs::read_to_string(task.folder.join("solncounter"))
            && let Some(n) = text.split_whitespace().next().and_then(|t| t.parse().ok())
        {
            own = n;
            task.found.store(n, Ordering::Relaxed);
        }
        std::thread::sleep(Duration::from_millis(pause));
        pause = (pause * 2).min(50);
    }
}
