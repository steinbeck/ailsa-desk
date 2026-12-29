//! Two atoms that are not what was decided: other hydrogens, another hybridisation.
//!
//! One such error seldom comes alone. The formula fixes the sum of the hydrogens, and sp2 atoms come in pairs, so with one atom read
//! wrongly at least one other is wrong as well, unless a hydrogen or a hybridisation is open elsewhere. So each atom is opened by
//! itself first, which takes few runs and finds the simplest explanation; then two at a time, which finds every exchange. If
//! something fits then, and with all correlations, the atoms are as good a suspect as any of these.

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

/// What opening each atom by itself gave: changes that are enough alone, and whether every atom had an answer.
pub(super) fn single(bench: &Bench<'_>, problem: &Problem, options: &ConflictOptions) -> Listed<Vec<Changed>> {
    let mut atoms = decided(problem);
    atoms.sort_by_key(|i| !carbon(problem, *i));
    let sets: Vec<Vec<usize>> = atoms.into_iter().map(|i| vec![i]).collect();
    let mut found = tried(bench, problem, &sets, options);
    found.list = in_order(problem, needed(found.list));
    found
}

/// Changes of one or two atoms that would let something fit, each once, after the atoms have been tried by themselves. Of each pair
/// one way is named in which it helps. Pairs with an atom that the contradictory statements name come first, those with an
/// atom that is enough alone last; the time may not be enough for all.
pub(super) fn exchanges(
    bench: &Bench<'_>,
    problem: &Problem,
    core: &[Statement],
    alone: Listed<Vec<Changed>>,
    options: &ConflictOptions,
) -> Listed<Vec<Changed>> {
    let named = named(problem, core);
    let atoms = decided(problem);
    let mut pairs: Vec<Vec<usize>> =
        atoms.iter().enumerate().flat_map(|(k, i)| atoms[k + 1..].iter().map(move |j| vec![*i, *j])).collect();
    let known = |i: &usize| alone.list.iter().flatten().any(|c| c.atom == *i);
    // Most often two carbons were mistaken for each other.
    pairs.sort_by_key(|pair| {
        let carbons = pair.iter().all(|i| carbon(problem, *i));
        (pair.iter().any(known), !carbons, !pair.iter().any(|i| named.contains(i)))
    });
    let Listed { list, complete } = tried(bench, problem, &pairs, options);
    let list = in_order(problem, needed(alone.list.into_iter().chain(list).collect()));
    Listed { list, complete: complete && alone.complete }
}

/// Atoms of which something was decided. Equivalent ones change together, which would be four.
fn decided(problem: &Problem) -> Vec<usize> {
    let atoms = problem.atoms.iter().enumerate();
    atoms
        .filter(|(_, a)| a.class.is_none() && (a.hydrogens.len() == 1 || a.hybrid.len() == 1))
        .map(|(i, _)| i)
        .collect()
}

fn carbon(problem: &Problem, atom: usize) -> bool {
    problem.atoms[atom].element == "C"
}

/// Opens the atoms of each set and names the smallest change of theirs with which something fits.
fn tried(bench: &Bench<'_>, problem: &Problem, sets: &[Vec<usize>], options: &ConflictOptions) -> Listed<Vec<Changed>> {
    let before = bench.runs();
    let answers = bench.each(sets, |n, set, limits| {
        if before + n >= options.most_runs {
            return Err(());
        }
        let open = set.iter().fold(problem.clone(), |p, atom| {
            p.without(&Statement::Hydrogens { atom: *atom }).without(&Statement::Hybridisation { atom: *atom })
        });
        let limits = Limits { time: limits.time.min(options.each_pair), solutions: 1000, ..limits };
        let result = bench.search(&open, limits, true);
        let found = result.candidates.iter().flat_map(|c| &c.assignments).map(|s| changes(problem, s, set));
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
    Listed { list: answers.into_iter().filter_map(|a| a.ok().flatten()).collect(), complete }
}

/// The simplest explanation first: one atom, two atoms taken for each other, then other hydrogens, then another hybridisation.
fn in_order(problem: &Problem, mut list: Vec<Vec<Changed>>) -> Vec<Vec<Changed>> {
    let was =
        |c: &Changed| (problem.atoms[c.atom].hydrogens.first().copied(), problem.atoms[c.atom].hybrid.first().copied());
    let is = |c: &Changed| (Some(c.hydrogens), Some(c.hybrid));
    list.sort_by_key(|pair| {
        let swapped = matches!(&pair[..], [a, b] if is(a) == was(b) && is(b) == was(a));
        (pair.len(), !swapped, pair.iter().filter(|c| other_hybrid(problem, c)).count())
    });
    list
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

fn changes(problem: &Problem, s: &Structure, set: &[usize]) -> Vec<Changed> {
    let near = s.neighbours();
    let now = |atom: usize| Changed { atom, hydrogens: s.nodes[atom].hydrogens, hybrid: s.hybrid(&near, atom) };
    let differs = |c: &Changed| !problem.atoms[c.atom].hydrogens.contains(&c.hydrogens) || other_hybrid(problem, c);
    set.iter().copied().map(now).filter(differs).collect()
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
