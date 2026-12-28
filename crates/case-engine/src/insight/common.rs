//! What a large number of candidates have in common, where they differ, and which further correlation would divide them.

use crate::problem::{LinkKind, Problem};
use crate::rings::rings;
use crate::search::Candidate;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

/// A bond between two atoms of the problem. Atoms that cannot be told apart (several oxygens nothing is known about)
/// are taken as one, named by the first of them; see [`Problem::interchangeable`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommonBond {
    pub a: usize,
    pub b: usize,
    /// Candidates that have the bond in each of their assignments.
    pub always: usize,
    /// Candidates that have it in some of their assignments, but not in all.
    pub sometimes: usize,
}

/// An atom whose neighbours are not settled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changeable {
    pub atom: usize,
    /// Number of different sets of neighbours.
    pub surroundings: usize,
    /// The most frequent set ...
    pub usual: Vec<usize>,
    /// ... and the number of assignments that have it.
    pub usual_in: usize,
}

/// Candidates with the same rings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RingProfile {
    /// Atoms in each ring system, ascending. Rings that share only one atom are separate systems.
    pub systems: Vec<usize>,
    /// Sizes of the smallest independent rings, ascending.
    pub rings: Vec<u8>,
    pub candidates: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Common {
    pub candidates: usize,
    pub assignments: usize,
    /// Bonds present in at least the share of the candidates asked for, those in all candidates first.
    pub bonds: Vec<CommonBond>,
    /// Atoms with more than one set of neighbours, the most changeable first.
    pub changeable: Vec<Changeable>,
    /// Most frequent first.
    pub rings: Vec<RingProfile>,
}

/// Collects what the candidates share. `share` is the part of the candidates, from 0 to 1, in which a bond has to be
/// possible to be listed: with 1.0 only bonds every candidate has or may have.
///
/// The numbers describe the list given. If the search that made it was not complete, "in all candidates" means in all
/// that were found.
pub fn common(problem: &Problem, candidates: &[Candidate], share: f64) -> Common {
    let same = problem.interchangeable();
    let n = problem.atoms.len();
    let mut found = Common { candidates: candidates.len(), ..Common::default() };
    let mut always = vec![0usize; n * n];
    let mut sometimes = vec![0usize; n * n];
    let mut here = vec![0usize; n * n];
    let mut surroundings: Vec<HashMap<Vec<usize>, usize>> = vec![HashMap::new(); n];
    let mut profiles: BTreeMap<(Vec<usize>, Vec<u8>), usize> = BTreeMap::new();
    for candidate in candidates {
        if let Some(first) = candidate.assignments.first() {
            let rings = rings(first);
            let mut systems: Vec<usize> = rings.systems.iter().map(Vec::len).collect();
            systems.sort_unstable();
            *profiles.entry((systems, rings.sizes)).or_default() += 1;
        }
        let assigned = candidate.assignments.iter().filter(|s| s.assigned && s.nodes.len() == n);
        let mut assignments = 0;
        let mut touched: Vec<usize> = Vec::new();
        for structure in assigned {
            assignments += 1;
            let mut around: Vec<Vec<usize>> = vec![Vec::new(); n];
            let mut bonds: Vec<usize> = Vec::with_capacity(structure.bonds.len());
            for &(a, b, _) in &structure.bonds {
                let (x, y) = (same[a], same[b]);
                bonds.push(x.min(y) * n + x.max(y));
                around[a].push(y);
                around[b].push(x);
            }
            bonds.sort_unstable();
            bonds.dedup();
            for bond in bonds {
                if here[bond] == 0 {
                    touched.push(bond);
                }
                here[bond] += 1;
            }
            // Which of several atoms without a name has which neighbours says nothing.
            for (atom, mut neighbours) in around.into_iter().enumerate().filter(|(i, _)| same[*i] == *i) {
                neighbours.sort_unstable();
                if let Some(count) = surroundings[atom].get_mut(&neighbours) {
                    *count += 1;
                } else {
                    surroundings[atom].insert(neighbours, 1);
                }
            }
        }
        for bond in touched {
            *if here[bond] == assignments { &mut always[bond] } else { &mut sometimes[bond] } += 1;
            here[bond] = 0;
        }
        found.assignments += assignments;
    }
    #[allow(clippy::cast_precision_loss)]
    let listed = |count: usize| count > 0 && count as f64 >= share * candidates.len() as f64;
    found.bonds = (0..n * n)
        .filter(|i| listed(always[*i] + sometimes[*i]))
        .map(|i| CommonBond { a: i / n, b: i % n, always: always[i], sometimes: sometimes[i] })
        .collect();
    found.bonds.sort_by_key(|b| (Reverse(b.always), Reverse(b.sometimes)));
    let grouped = |atom: usize| same.iter().filter(|s| **s == atom).count() > 1;
    for (atom, sets) in surroundings.into_iter().enumerate().filter(|(i, sets)| sets.len() > 1 && !grouped(*i)) {
        let distinct = sets.len();
        let usual = sets.into_iter().min_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if let Some((usual, usual_in)) = usual {
            found.changeable.push(Changeable { atom, surroundings: distinct, usual, usual_in });
        }
    }
    found.changeable.sort_by_key(|c| (Reverse(c.surroundings), c.usual_in, c.atom));
    found.rings =
        profiles.into_iter().map(|((systems, rings), candidates)| RingProfile { systems, rings, candidates }).collect();
    found.rings.sort_by_key(|p| Reverse(p.candidates));
    found
}

/// A correlation that would divide the candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: LinkKind,
    /// The carbon (HMBC) or the first proton-bearing atom (COSY).
    pub a: usize,
    /// The atom with the proton.
    pub b: usize,
    /// Candidates in which the pair is within the usual reach in each assignment, in some, in none. If the signal is
    /// seen as an ordinary one, the last ones drop out. If it is not seen, that excludes nothing for certain.
    pub always: usize,
    pub sometimes: usize,
    pub never: usize,
    /// Links that already connect the pair without being used: evidence that is there and was held back.
    pub held: Vec<String>,
}

/// Lists the correlations between carbons and protons on carbon that are not used yet and that some candidates allow and
/// others do not, those that come closest to dividing them in halves first, at most `most`.
pub fn next_evidence(problem: &Problem, candidates: &[Candidate], most: usize) -> Vec<Evidence> {
    let n = problem.atoms.len();
    let carbon: Vec<bool> = problem.atoms.iter().map(|a| a.element == "C").collect();
    // For HMBC (0) and COSY (1) and each pair: candidates with the pair in all or in some assignments.
    let mut always = vec![0usize; 2 * n * n];
    let mut sometimes = vec![0usize; 2 * n * n];
    let mut here = vec![0usize; 2 * n * n];
    let mut last = vec![0usize; 2 * n * n];
    let mut stamp = 0;
    let mut total = 0;
    for candidate in candidates {
        let mut touched: Vec<usize> = Vec::new();
        let mut assignments = 0;
        for structure in candidate.assignments.iter().filter(|s| s.assigned && s.nodes.len() == n) {
            assignments += 1;
            stamp += 1;
            let near = structure.neighbours();
            let mut mark = |i: usize| {
                if last[i] != stamp {
                    last[i] = stamp;
                    if here[i] == 0 {
                        touched.push(i);
                    }
                    here[i] += 1;
                }
            };
            for b in (0..n).filter(|b| carbon[*b] && structure.nodes[*b].hydrogens > 0) {
                for &(next, _) in &near[b] {
                    if carbon[next] {
                        mark(next * n + b);
                        if next < b && structure.nodes[next].hydrogens > 0 {
                            mark(n * n + next * n + b);
                        }
                    }
                    for &(a, _) in near[next].iter().filter(|(a, _)| *a != b && carbon[*a]) {
                        mark(a * n + b);
                    }
                }
            }
        }
        total += usize::from(assignments > 0);
        for pair in touched {
            *if here[pair] == assignments { &mut always[pair] } else { &mut sometimes[pair] } += 1;
            here[pair] = 0;
        }
    }
    let joins = |kind: LinkKind, used: bool, a: usize, b: usize| {
        problem.links.iter().filter(move |l| {
            let there = l.a.contains(&a) && l.b.contains(&b);
            let back = kind == LinkKind::Cosy && l.a.contains(&b) && l.b.contains(&a);
            l.used == used && l.kind == kind && (there || back)
        })
    };
    let mut list: Vec<Evidence> = Vec::new();
    for (i, (&always, &sometimes)) in always.iter().zip(&sometimes).enumerate() {
        let kind = if i < n * n { LinkKind::Hmbc } else { LinkKind::Cosy };
        let (a, b) = (i % (n * n) / n, i % n);
        let never = total - always - sometimes;
        // Known by a link that names just this pair; one of several possible partners leaves the question open.
        let known = |l: &&crate::problem::LinkSpec| l.a.len() == 1 && l.b.len() == 1;
        if always + sometimes == 0 || never == 0 || joins(kind, true, a, b).any(|l| known(&l)) {
            continue;
        }
        let held = joins(kind, false, a, b).map(|l| l.id.clone()).collect();
        list.push(Evidence { kind, a, b, always, sometimes, never, held });
    }
    list.sort_by_key(|e| (Reverse(e.never.min(total - e.never)), e.sometimes, e.a, e.b));
    list.truncate(most);
    list
}
