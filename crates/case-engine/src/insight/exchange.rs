//! Two atoms that are not what was decided: other hydrogens, another hybridisation.
//!
//! One such error never comes alone. The formula fixes the sum of the hydrogens, and sp2 atoms come in pairs, so with one atom
//! read wrongly at least one other is wrong as well. Opening a single atom therefore changes nothing; opening two at a time
//! finds every exchange. If something fits then, and with all correlations, the atoms are as good a suspect as any of these.

use super::Bench;
use super::conflict::{ConflictOptions, Listed};
use crate::graph::Structure;
use crate::problem::{Problem, Statement};
use crate::search::{Limits, Outcome};
use serde::{Deserialize, Serialize};

/// What an atom would have to be. At least one of both differs from what was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Changed {
    pub atom: usize,
    pub hydrogens: u8,
    pub hybrid: u8,
}

/// Changes of one or two atoms that would let something fit, each once. Pairs are tried, each for one way in which it helps; where a
/// hydrogen or a hybridisation is open elsewhere, one of the two atoms can be enough. Pairs with an atom that the
/// contradictory statements name come first; the time may not be enough for all.
pub(super) fn exchanges(
    bench: &Bench<'_>,
    problem: &Problem,
    core: &[Statement],
    options: &ConflictOptions,
) -> Listed<Vec<Changed>> {
    let named = named(problem, core);
    let decided = |i: &usize| {
        let a = &problem.atoms[*i];
        // Equivalent atoms change together, which would be four.
        a.class.is_none() && (a.hydrogens.len() == 1 || a.hybrid.len() == 1)
    };
    let atoms: Vec<usize> = (0..problem.atoms.len()).filter(decided).collect();
    let mut pairs: Vec<(usize, usize)> =
        atoms.iter().enumerate().flat_map(|(k, i)| atoms[k + 1..].iter().map(move |j| (*i, *j))).collect();
    // Most often two carbons were mistaken for each other.
    let carbon = |i: usize| problem.atoms[i].element == "C";
    pairs.sort_by_key(|(i, j)| (!(carbon(*i) && carbon(*j)), !(named.contains(i) || named.contains(j))));
    let before = bench.runs();
    let answers = bench.each(&pairs, |n, (i, j), limits| {
        if before + n >= options.most_runs {
            return Err(());
        }
        let open = [*i, *j].into_iter().fold(problem.clone(), |p, atom| {
            p.without(&Statement::Hydrogens { atom }).without(&Statement::Hybridisation { atom })
        });
        let limits = Limits { time: limits.time.min(options.each_pair), solutions: 1000, ..limits };
        let result = bench.search(&open, limits, true);
        let found = result.candidates.iter().flat_map(|c| &c.assignments).map(|s| changes(problem, s, [*i, *j]));
        let least =
            |list: &Vec<Changed>| (list.len(), list.iter().filter(|c| other_hybrid(problem, c)).count(), list.clone());
        match found.min_by_key(least) {
            Some(list) => Ok(Some(list)),
            None if result.outcome == Outcome::NoSolution => Ok(None),
            None if result.outcome == Outcome::Refused && result.combinations.is_empty() => Ok(None),
            None => Err(()),
        }
    });
    let complete = answers.iter().all(Result::is_ok);
    let mut list = needed(answers.into_iter().filter_map(|a| a.ok().flatten()).collect());
    // The simplest explanation first: one atom, two atoms taken for each other, then other hydrogens, then another hybridisation.
    let was =
        |c: &Changed| (problem.atoms[c.atom].hydrogens.first().copied(), problem.atoms[c.atom].hybrid.first().copied());
    let is = |c: &Changed| (Some(c.hydrogens), Some(c.hybrid));
    list.sort_by_key(|pair| {
        let swapped = matches!(&pair[..], [a, b] if is(a) == was(b) && is(b) == was(a));
        (pair.len(), !swapped, pair.iter().filter(|c| other_hybrid(problem, c)).count())
    });
    Listed { list, complete }
}

/// Each change once, and none that says more than needed: every pair with an atom that is enough by itself comes to that one change,
/// or adds something to it that changes nothing.
fn needed(mut list: Vec<Vec<Changed>>) -> Vec<Vec<Changed>> {
    list.sort();
    list.dedup();
    let all = list.clone();
    let enough = |of: &Vec<Changed>| all.iter().any(|l| l.len() < of.len() && l.iter().all(|c| of.contains(c)));
    list.retain(|l| !enough(l));
    list
}

fn other_hybrid(problem: &Problem, changed: &Changed) -> bool {
    !problem.atoms[changed.atom].hybrid.contains(&changed.hybrid)
}

fn changes(problem: &Problem, s: &Structure, pair: [usize; 2]) -> Vec<Changed> {
    let near = s.neighbours();
    let now = |atom: usize| Changed { atom, hydrogens: s.nodes[atom].hydrogens, hybrid: s.hybrid(&near, atom) };
    let differs = |c: &Changed| !problem.atoms[c.atom].hydrogens.contains(&c.hydrogens) || other_hybrid(problem, c);
    pair.into_iter().map(now).filter(differs).collect()
}

/// Atoms the statements speak about.
fn named(problem: &Problem, statements: &[Statement]) -> Vec<usize> {
    let mut atoms = Vec::new();
    for statement in statements {
        match statement {
            Statement::Link { id } => {
                let links = problem.links.iter().filter(|l| l.id == *id);
                atoms.extend(links.flat_map(|l| l.a.iter().chain(&l.b).copied()));
            }
            Statement::Bond { id } => {
                atoms.extend(problem.bonds.iter().filter(|b| b.id == *id).flat_map(|b| [b.a, b.b]));
            }
            Statement::Rule { id } => {
                atoms.extend(problem.rules.iter().filter(|r| r.id == *id).flat_map(|r| r.atoms.clone()));
            }
            _ => {}
        }
    }
    atoms
}

#[cfg(test)]
mod tests {
    use super::{Changed, needed};

    #[test]
    fn what_is_enough_is_said_once_and_without_more() {
        let to = |atom, hydrogens| Changed { atom, hydrogens, hybrid: 3 };
        let (one, more, pair) = (vec![to(7, 1)], vec![to(3, 2), to(7, 1)], vec![to(3, 2), to(7, 2)]);
        let list = needed(vec![more, one.clone(), pair.clone(), one.clone(), pair.clone()]);
        assert_eq!(list, [pair, one], "the other change of the same atom needs its partner");
    }
}
