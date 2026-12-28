//! What a single assumption carries: how many structures there would be without it.

use super::{Bench, Count, InsightError, Lab};
use crate::problem::{Problem, Statement};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Carried {
    pub statement: Statement,
    /// Solutions of the problem without the statement.
    pub without: Count,
    /// Structures that are possible only without the statement. A lower bound unless both searches are complete.
    pub more: usize,
    /// Both searches are complete.
    pub complete: bool,
    /// The statement follows from the rest: a decided hydrogen count or hybridisation to which formula, valences and the
    /// other atoms leave no alternative. Giving up this one alone cannot change anything.
    pub forced: bool,
}

/// Counts the solutions without each of the statements, one at a time, and compares them with `with`, the solutions of
/// the problem as it stands (see [`Count`]). `report` gets each answer as soon as it is there, from another thread.
///
/// [`Problem::statements`] and [`Problem::decisions`] list what can be asked.
pub fn assumptions(
    lab: &Lab<'_>,
    problem: &Problem,
    statements: &[Statement],
    report: &(dyn Fn(&Carried) + Sync),
) -> Result<(Count, Vec<Carried>), InsightError> {
    let bench = Bench::open(lab)?;
    let share = crate::search::Limits { time: bench.share(statements.len() + 1), ..lab.limits };
    let with = Count::of(&bench.search(problem, share, false));
    let before = problem.combinations(lab.limits.combinations);
    let carried = bench.each(statements, |_, statement, limits| {
        let weaker = problem.without(statement);
        let forced = matches!(statement, Statement::Hydrogens { .. } | Statement::Hybridisation { .. }) && {
            let after = weaker.combinations(limits.combinations);
            let plain =
                |c: &crate::problem::Combinations| c.list.iter().map(|c| c.assignment.clone()).collect::<Vec<_>>();
            !after.more && after.skipped == 0 && before.skipped == 0 && plain(&after) == plain(&before)
        };
        let without = if forced { with.clone() } else { Count::of(&bench.search(&weaker, limits, false)) };
        let new = without.candidates.iter().filter(|c| with.candidates.binary_search(c).is_err()).count();
        let answer = Carried {
            statement: statement.clone(),
            more: new,
            complete: with.outcome.is_complete() && without.outcome.is_complete(),
            without,
            forced,
        };
        report(&answer);
        answer
    });
    Ok((with, carried))
}
