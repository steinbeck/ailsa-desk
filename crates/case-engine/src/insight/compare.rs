//! What separates candidates: how long each correlation is in each of them, and which bonds only some have.

use crate::check::span;
use crate::graph::{Distances, Structure};
use crate::problem::{LinkKind, LinkSpec, Problem};
use crate::search::Candidate;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeSet;

/// Largest number of equally good assignments of a candidate that are tried against each other.
const MOST_TIED: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRow {
    pub id: String,
    pub kind: LinkKind,
    pub used: bool,
    /// For each candidate the bonds between the nuclei in the assignment shown; `None` if there is no such pair.
    pub bonds: Vec<Option<u8>>,
    /// For each candidate: is that within the reach of the link?
    pub within: Vec<bool>,
    /// For each candidate the fewest and most bonds in any of its assignments. If this is wider than `bonds`, the number
    /// depends on how the signals are assigned, not on the structure alone.
    pub range: Vec<Option<(u8, u8)>>,
    /// The candidates differ in `bonds`.
    pub differs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondRow {
    pub a: usize,
    pub b: usize,
    /// Bond order in each candidate, 0 where the bond is missing.
    pub orders: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    /// For each candidate the position of the assignment shown in [`Candidate::assignments`].
    pub shown: Vec<usize>,
    /// For each candidate how many assignments it has.
    pub assignments: Vec<usize>,
    /// Links that only some candidates satisfy, then those of different length that are outside their reach in at least
    /// one candidate, then those of different length within it, then the rest.
    pub links: Vec<LinkRow>,
    /// Bonds between the same two atoms that only some candidates have.
    pub bonds: Vec<BondRow>,
}

/// Compares candidates link by link. `links` may hold more than the problem: used ones, those held back, rejected ones.
///
/// A candidate often has several assignments of the signals. Shown is the one that puts it in the best light: with the
/// most links within their reach. A link that is too long there cannot be blamed on a clumsy assignment. Among equally
/// good ones the candidates are shown as similar as possible, with the most bonds in common, so that what differs is due
/// to the constitution and not to the numbering. Candidates without named atoms cannot be compared and give no rows.
pub fn compare(problem: &Problem, links: &[LinkSpec], candidates: &[&Candidate]) -> Comparison {
    let same = problem.interchangeable();
    let distances: Vec<Vec<Distances>> =
        candidates.iter().map(|c| c.assignments.iter().map(Structure::distances).collect()).collect();
    let length = |link: &LinkSpec, c: usize, k: usize| span(link, &candidates[c].assignments[k], &distances[c][k]);
    let within = |link: &LinkSpec, bonds: Option<u8>| {
        let (least, most) = link.effective_reach();
        bonds.is_some_and(|b| (least..=most).contains(&b))
    };
    // The best assignments of each candidate, as positions.
    let best: Vec<Vec<usize>> = (0..candidates.len())
        .map(|c| {
            let score = |k: usize| links.iter().filter(|l| within(l, length(l, c, k))).count();
            let scores: Vec<usize> = (0..candidates[c].assignments.len()).map(score).collect();
            let top = scores.iter().max().copied().unwrap_or(0);
            (0..scores.len()).filter(|k| scores[*k] == top).take(MOST_TIED).collect()
        })
        .collect();
    let shown = most_alike(candidates, &best, &same);
    let mut rows: Vec<LinkRow> = links
        .iter()
        .map(|link| {
            let bonds: Vec<Option<u8>> =
                shown.iter().enumerate().map(|(c, k)| k.and_then(|k| length(link, c, k))).collect();
            let range = (0..candidates.len()).map(|c| {
                let all = (0..candidates[c].assignments.len()).filter_map(|k| length(link, c, k));
                all.fold(None, |r: Option<(u8, u8)>, d| Some(r.map_or((d, d), |(a, b)| (a.min(d), b.max(d)))))
            });
            LinkRow {
                id: link.id.clone(),
                kind: link.kind,
                used: link.used,
                within: bonds.iter().map(|b| within(link, *b)).collect(),
                range: range.collect(),
                differs: bonds.windows(2).any(|w| w[0] != w[1]),
                bonds,
            }
        })
        .collect();
    let spread = |r: &LinkRow| {
        let known = r.bonds.iter().map(|b| b.unwrap_or(u8::MAX));
        known.clone().max().unwrap_or(0) - known.min().unwrap_or(0)
    };
    let rank = |r: &LinkRow| match (r.within.windows(2).any(|w| w[0] != w[1]), r.differs, r.within.contains(&false)) {
        (true, ..) => 0,
        (_, true, true) => 1,
        (_, true, false) => 2,
        _ => 3,
    };
    rows.sort_by_key(|r| (rank(r), Reverse(spread(r))));
    Comparison {
        bonds: different_bonds(candidates, &shown, &same),
        shown: shown.iter().map(|k| k.unwrap_or(0)).collect(),
        assignments: candidates.iter().map(|c| c.assignments.len()).collect(),
        links: rows,
    }
}

/// Pairs of atoms, smaller first.
type Pairs = BTreeSet<(usize, usize)>;

/// Bonds between atoms, those that cannot be told apart taken as one.
fn named_bonds(structure: &Structure, same: &[usize]) -> Pairs {
    let name = |i: usize| same.get(i).copied().unwrap_or(i);
    let bonds = structure.bonds.iter().map(|&(a, b, _)| (name(a), name(b)));
    bonds.map(|(a, b)| (a.min(b), a.max(b))).collect()
}

/// Picks one of the best assignments for each candidate: the first two so that they share the most bonds, each further
/// one closest to the first.
fn most_alike(candidates: &[&Candidate], best: &[Vec<usize>], same: &[usize]) -> Vec<Option<usize>> {
    let bonds: Vec<Vec<(usize, Pairs)>> = best
        .iter()
        .zip(candidates)
        .map(|(list, c)| list.iter().map(|k| (*k, named_bonds(&c.assignments[*k], same))).collect())
        .collect();
    let mut shown: Vec<Option<usize>> = bonds.iter().map(|list| list.first().map(|b| b.0)).collect();
    let common = |a: &Pairs, b: &Pairs| a.intersection(b).count();
    let mut reference = bonds.first().and_then(|list| list.first());
    if let [first, second, ..] = &bonds[..] {
        let pairs = first.iter().flat_map(|a| second.iter().map(move |b| (a, b)));
        // The first of equally good pairs, so that the result does not depend on chance.
        if let Some((a, b)) = pairs.min_by_key(|(a, b)| Reverse(common(&a.1, &b.1))) {
            (shown[0], shown[1]) = (Some(a.0), Some(b.0));
            reference = Some(a);
        }
    }
    if let Some(reference) = reference {
        for (list, shown) in bonds.iter().zip(&mut shown).skip(2) {
            *shown = list.iter().min_by_key(|b| Reverse(common(&reference.1, &b.1))).map(|b| b.0);
        }
    }
    shown
}

fn different_bonds(candidates: &[&Candidate], shown: &[Option<usize>], same: &[usize]) -> Vec<BondRow> {
    let structures: Vec<Option<&Structure>> = shown
        .iter()
        .zip(candidates)
        .map(|(k, c)| k.and_then(|k| c.assignments.get(k)).filter(|s| s.assigned))
        .collect();
    let all: Pairs = structures.iter().flatten().flat_map(|s| named_bonds(s, same)).collect();
    let name = |i: usize| same.get(i).copied().unwrap_or(i);
    let order = |s: &Structure, a: usize, b: usize| {
        let between = |x: usize, y: usize| (name(x).min(name(y)), name(x).max(name(y))) == (a, b);
        s.bonds.iter().filter(|(x, y, _)| between(*x, *y)).map(|b| b.2).max().unwrap_or(0)
    };
    all.into_iter()
        .map(|(a, b)| BondRow { a, b, orders: structures.iter().map(|s| s.map_or(0, |s| order(s, a, b))).collect() })
        .filter(|row| row.orders.contains(&0))
        .collect()
}
