//! What each reading of a correlation would leave: an ordinary one, one that may reach further, none at all.

use super::{Bench, InsightError, Lab, kept_by};
use crate::problem::{LinkSpec, Problem};
use crate::search::{Limits, Outcome, SearchResult, lock};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// How a correlation is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Reading {
    /// Imposed with the reach its kind usually has (two or three bonds for HMBC).
    Ordinary,
    /// Imposed, this one alone, with at most so many bonds between the nuclei.
    UpTo {
        bonds: u8,
    },
    NotUsed,
}

impl Reading {
    fn apply(self, link: &mut LinkSpec) {
        (link.used, link.reach) = match self {
            Self::Ordinary => (true, None),
            Self::UpTo { bonds } => {
                let (least, most) = link.kind.usual_reach();
                (true, Some((least, bonds.max(most))))
            }
            Self::NotUsed => (false, link.reach),
        };
    }

    fn of(self, problem: &Problem, link: usize) -> Problem {
        let mut p = problem.clone();
        if let Some(link) = p.links.get_mut(link) {
            self.apply(link);
        }
        p
    }
}

/// Size of a set of solutions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Count {
    /// Without a complete outcome the numbers are lower bounds.
    pub outcome: Outcome,
    /// Different constitutions.
    pub structures: usize,
    /// Constitutions with their different assignments of the signals.
    pub assignments: usize,
    /// Identities of the structures, sorted.
    pub candidates: Vec<String>,
    /// Counted among the solutions of a weaker problem that was searched completely, not with a run of its own.
    pub derived: bool,
    pub message: Option<String>,
}

impl Count {
    pub(super) fn of(result: &SearchResult) -> Self {
        Self {
            outcome: result.outcome,
            structures: result.candidates.len(),
            assignments: result.assignments(),
            candidates: result.candidates.iter().map(|c| c.identity.clone()).collect(),
            derived: false,
            message: result.message.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingCount {
    pub reading: Reading,
    pub count: Count,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhatIf {
    /// Id of the link.
    pub link: String,
    /// Ordinary, then each reach asked for, then not used.
    pub readings: Vec<ReadingCount>,
}

/// Counts what is left for each reading of each of the links, all else as the problem states it.
///
/// `reaches` are the numbers of bonds to try beside the usual reach, such as `[4, 5]`. `report` gets the answer for a
/// link as soon as it is there, from another thread; the returned list has the order of `links`.
///
/// The problem without the link is searched; the stricter readings are counted among its solutions. Links that are not
/// used at present share a single run. Only if that search does not finish, the stricter readings get runs of their own.
pub fn what_if(
    lab: &Lab<'_>,
    problem: &Problem,
    links: &[String],
    reaches: &[u8],
    report: &(dyn Fn(&WhatIf) + Sync),
) -> Result<Vec<WhatIf>, InsightError> {
    let bench = Bench::open(lab)?;
    let place = |id: &String| problem.links.iter().position(|l| l.id == *id);
    let places: Vec<usize> = links
        .iter()
        .map(|id| place(id).ok_or_else(|| InsightError::UnknownLink(id.clone())))
        .collect::<Result<_, _>>()?;
    // Each group of links shares the problem without them.
    let (held, used): (Vec<usize>, Vec<usize>) = (0..places.len()).partition(|i| !problem.links[places[*i]].used);
    let mut groups: Vec<Vec<usize>> = used.into_iter().map(|i| vec![i]).collect();
    if !held.is_empty() {
        groups.insert(0, held);
    }
    let answers: Mutex<Vec<Option<WhatIf>>> = Mutex::new(vec![None; links.len()]);
    bench.each(&groups, |_, group, limits| {
        let Some(first) = group.first() else { return };
        let without = bench.search(&Reading::NotUsed.of(problem, places[*first]), limits, false);
        for &i in group {
            let answer = WhatIf {
                link: links[i].clone(),
                readings: readings(&bench, problem, places[i], reaches, &without, limits),
            };
            report(&answer);
            lock(&answers)[i] = Some(answer);
        }
    });
    Ok(answers.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect())
}

fn readings(
    bench: &Bench<'_>,
    problem: &Problem,
    link: usize,
    reaches: &[u8],
    without: &SearchResult,
    limits: Limits,
) -> Vec<ReadingCount> {
    let stricter =
        std::iter::once(Reading::Ordinary).chain(reaches.iter().map(|bonds| Reading::UpTo { bonds: *bonds }));
    let mut list: Vec<ReadingCount> = stricter
        .map(|reading| {
            let read = reading.of(problem, link);
            let count = if without.outcome.is_complete() {
                kept_by(&read, without)
            } else {
                Count::of(&bench.search(&read, limits, false))
            };
            ReadingCount { reading, count }
        })
        .collect();
    list.push(ReadingCount { reading: Reading::NotUsed, count: Count::of(without) });
    list
}
