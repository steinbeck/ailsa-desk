//! How a search that falls into parts uses its time, and what it says when a part cannot have a solution. With an engine
//! made up for the purpose; needs no program.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use case_engine::engine::{Abilities, End, Engine, Input, Part, Task, Unable};
use case_engine::graph::Structure;
use case_engine::problem::{Assignment, Problem};
use case_engine::search::{Cancel, Limits, Outcome, SearchResult, search_with};
use common::{LIMITS, atom};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Never finishes the whole. The parts take as long as told and end as told; which one it is stands in the extra lines.
struct Staged {
    parts: Vec<(Duration, End)>,
    runs: AtomicU32,
}

impl Engine for Staged {
    fn name(&self) -> &'static str {
        "Staged"
    }
    fn abilities(&self) -> Abilities {
        Abilities { assigns_atoms: true, uses: Part::ALL.to_vec() }
    }
    fn unavailable(&self) -> Option<String> {
        None
    }
    fn input(&self, problem: &Problem, _: &Assignment, _: u32) -> Result<Input, Unable> {
        let weakened = if problem.extra_lsd.is_empty() { vec!["whole".to_owned()] } else { Vec::new() };
        Ok(Input { weakened, ..Input::default() })
    }
    fn split(&self, problem: &Problem, _: &Assignment) -> Option<Vec<Problem>> {
        let part = |i: usize| Problem { extra_lsd: i.to_string(), ..problem.clone() };
        problem.extra_lsd.is_empty().then(|| (0..self.parts.len()).map(part).collect())
    }
    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let part = task.problem.extra_lsd.parse::<usize>().ok().map(|i| &self.parts[i]);
        let begin = Instant::now();
        while part.is_none_or(|(time, _)| begin.elapsed() < *time) {
            if task.cancel.is_cancelled() {
                return End::Cancelled;
            }
            if Instant::now() >= task.deadline {
                return End::TimeLimit;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let end = part.unwrap().1.clone();
        if end == End::Complete {
            take(Structure::of(task.problem, task.assignment, [(0, 1, 1)]));
        }
        end
    }
}

fn staged(parts: &[(u64, End)], time: u64, parallel: usize) -> (SearchResult, u32) {
    let parts = parts.iter().map(|(ms, end)| (Duration::from_millis(*ms), end.clone())).collect();
    let engine = Staged { parts, runs: AtomicU32::new(0) };
    let ethane = |i: u8| atom("C", &format!("C{i}"), None, &[3], &[3]);
    let problem = Problem { atoms: vec![ethane(1), ethane(2)], hydrogens: Some(6), ..Problem::default() };
    let limits = Limits { time: Duration::from_millis(time), parallel, ..LIMITS };
    let folder = tempfile::tempdir().unwrap();
    let result = search_with(&engine, &problem, folder.path(), limits, &Cancel::default(), &|_| {});
    (result, engine.runs.into_inner())
}

#[test]
fn time_the_quick_parts_leave_goes_to_the_slow_one() {
    // One part needs half of the time, the others end at once. Shared out equally there would not be enough for it.
    let mut parts = vec![(1500, End::Complete)];
    parts.extend(std::iter::repeat_n((0, End::Contradiction("at once".into())), 12));
    for parallel in [1, 4] {
        let (result, _) = staged(&parts, 4000, parallel);
        assert_eq!(
            result.outcome,
            Outcome::Solutions,
            "{parallel} at once: {:?} after {} s",
            result.message,
            result.seconds
        );
    }
}

#[test]
fn the_time_limit_is_named_only_when_the_time_is_used_up() {
    let mut parts = vec![(60_000, End::Complete), (0, End::Complete)];
    parts.extend(std::iter::repeat_n((0, End::Contradiction("at once".into())), 12));
    let (result, _) = staged(&parts, 2000, 2);
    assert_eq!((result.outcome, result.assignments()), (Outcome::TimeLimit, 1));
    assert!((1.9..2.6).contains(&result.seconds), "stopped after {} of 2 s", result.seconds);
}

#[test]
fn parts_run_side_by_side() {
    let (result, _) = staged(&vec![(400, End::Complete); 8], 5000, 8);
    assert_eq!(result.outcome, Outcome::Solutions);
    assert!(result.seconds < 2.5, "{} s for eight times 0.4 s", result.seconds);
}

#[test]
fn a_part_the_engine_cannot_read_is_a_fault_and_no_contradiction_of_the_entries() {
    let (result, _) = staged(&[(0, End::Complete), (0, End::Refused("error 999".into()))], 2000, 2);
    assert_eq!((result.outcome, result.message.as_deref()), (Outcome::Failed, Some("error 999")));
    assert_eq!(result.assignments(), 1);
}
