//! Does the answer stay the same when some correlations may reach further than usual?

use super::{Bench, InsightError, Lab};
use crate::check::violated;
use crate::problem::{Problem, Statement};
use crate::search::{SearchResult, lock};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// The solutions with a number of long correlations allowed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    /// So many correlations, any of those without a reach of their own, may be longer than usual ...
    pub allowed: u8,
    /// ... with at most so many bonds between the nuclei.
    pub reach: u8,
    /// All candidates of the stage, for a ranking. Look at the outcome first: only a complete stage is an answer.
    pub result: SearchResult,
    /// Candidates no earlier stage had.
    pub added: Vec<Added>,
    /// Candidates of earlier stages that are missing here because this stage was cut short. They belong to it as well.
    pub not_reached: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Added {
    pub identity: String,
    /// The links that would be long, one set for each group of assignments that agree in this; the smallest first.
    pub long: Vec<Vec<String>>,
}

/// Searches with 0, 1, ... `most` long correlations of up to `reach` bonds.
///
/// `report` gets the stages in this order, each as soon as it and all before it are there, from another thread. The
/// tolerance in the problem itself is ignored. Rankings are not made here: every stage carries its candidates.
pub fn stability(
    lab: &Lab<'_>,
    problem: &Problem,
    most: u8,
    reach: u8,
    report: &(dyn Fn(&Stage) + Sync),
) -> Result<Vec<Stage>, InsightError> {
    let bench = Bench::open(lab)?;
    let numbers: Vec<u8> = (0..=most).collect();
    let state = Mutex::new((vec![None; numbers.len()], Vec::<Stage>::new()));
    // The stages differ in effort by orders of magnitude and the first ones matter most, so each may use all the time.
    bench.each(&numbers, |i, &allowed, mut limits| {
        limits.time = bench.remaining();
        let tolerant = Problem { long_range: allowed, long_range_reach: reach, ..problem.clone() };
        let result = bench.search(&tolerant, limits, false);
        let mut state = lock(&state);
        let (waiting, done) = &mut *state;
        waiting[i] = Some(result);
        while let Some(result) = waiting.get_mut(done.len()).and_then(Option::take) {
            let stage = stage(problem, done, reach, result);
            report(&stage);
            done.push(stage);
        }
    });
    Ok(state.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).1)
}

fn stage(problem: &Problem, before: &[Stage], reach: u8, result: SearchResult) -> Stage {
    let known: BTreeSet<&str> =
        before.iter().flat_map(|s| s.result.candidates.iter().map(|c| c.identity.as_str())).collect();
    let here: BTreeSet<&str> = result.candidates.iter().map(|c| c.identity.as_str()).collect();
    let strict = Problem { long_range: 0, ..problem.clone() };
    let new = result.candidates.iter().filter(|c| !known.contains(c.identity.as_str()));
    let added = new.map(|c| {
        let mut sets: BTreeMap<Vec<String>, ()> = BTreeMap::new();
        for assignment in &c.assignments {
            let long = violated(&strict, assignment).into_iter().filter_map(|s| match s {
                Statement::Link { id } => Some(id),
                _ => None,
            });
            sets.insert(long.collect(), ());
        }
        let mut long: Vec<Vec<String>> = sets.into_keys().collect();
        long.sort_by_key(Vec::len);
        Added { identity: c.identity.clone(), long }
    });
    let added = added.collect();
    let not_reached = known.iter().filter(|c| !here.contains(*c)).map(|c| (*c).to_owned()).collect();
    Stage { allowed: u8::try_from(before.len()).unwrap_or(u8::MAX), reach, added, not_reached, result }
}
