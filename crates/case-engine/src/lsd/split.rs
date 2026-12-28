//! Splitting a problem into several that LSD can be told exactly, or at least more of.
//!
//! LSD has no words for "a proton on 9 or 10", and its tolerance for long couplings (`ELIM`) is both weaker than what is
//! meant and slow: with one exception that could be anywhere it hardly excludes anything until a structure is complete. Each
//! of these statements stands for a choice, and with the choice made LSD has the words:
//!
//! - no correlation is longer than usual, or this one is the first that is, or that one;
//! - the proton is on this atom, or on that one.

use super::input::MOST_IN_SET;
use crate::problem::{Assignment, LinkKind, LinkSpec, Problem};

/// More ways to place the protons than this are not worth it.
const MOST_PARTS: usize = 64;

/// The parts, or `None` if the problem needs no splitting, cannot be split, or falls into too many parts. A solution may
/// belong to several of them. A part may be worth splitting again.
pub(super) fn split(problem: &Problem, assignment: &Assignment) -> Option<Vec<Problem>> {
    if problem.long_range > 0 {
        return Some(by_first_exception(problem, assignment));
    }
    let mut parts = vec![problem.clone()];
    for (i, link) in problem.links.iter().enumerate().filter(|(_, l)| l.used && l.kind != LinkKind::OneBond) {
        let choices = choices(problem, assignment, link);
        if choices.len() * parts.len() > MOST_PARTS {
            return None;
        }
        if choices.len() > 1 {
            parts = parts.iter().flat_map(|p| choices.iter().map(move |choice| with(p, i, choice.clone()))).collect();
        }
    }
    (parts.len() > 1).then_some(parts)
}

/// Without any exception, and for each link that may be longer than usual the case that it is the first one. The links before
/// it are not longer then, the ones behind it may use what is left of the tolerance.
fn by_first_exception(problem: &Problem, assignment: &Assignment) -> Vec<Problem> {
    let near = Fixed::of(problem);
    let mut parts = vec![Problem { long_range: 0, ..problem.clone() }];
    let mut rest = problem.clone();
    rest.long_range -= 1;
    for (i, link) in problem.links.iter().enumerate() {
        let (from, usual) = link.kind.usual_reach();
        // A link with a reach of its own is no matter of the tolerance, and one that fixed bonds keep short is no exception.
        if !link.used || link.kind == LinkKind::OneBond || link.reach.is_some() || near.keeps_short(link, assignment) {
            continue;
        }
        if problem.long_range_reach > usual {
            parts.push(with(&rest, i, LinkSpec { reach: Some((usual + 1, problem.long_range_reach)), ..link.clone() }));
        }
        rest.links[i].reach = Some((from, usual));
    }
    parts
}

/// The atoms as far as given bonds connect them.
struct Fixed {
    bonds: Vec<(usize, usize)>,
}

impl Fixed {
    fn of(problem: &Problem) -> Self {
        Self { bonds: problem.bonds.iter().map(|b| (b.a, b.b)).collect() }
    }

    /// Whether the given bonds alone make sure that a link is within its usual reach.
    fn keeps_short(&self, link: &LinkSpec, assignment: &Assignment) -> bool {
        let carries = |i: usize| assignment.hydrogens.get(i).is_some_and(|h| *h > 0);
        let most = usize::from(link.kind.usual_reach().1 - link.kind.outside());
        link.a.iter().filter(|a| link.kind != LinkKind::Cosy || carries(**a)).any(|a| {
            let around = self.within(*a, most);
            link.b.iter().any(|b| b != a && carries(*b) && around.contains(b))
        })
    }

    /// Atoms at most so many given bonds away.
    fn within(&self, atom: usize, bonds: usize) -> Vec<usize> {
        let mut reached = vec![atom];
        let mut last = 0;
        for _ in 0..bonds {
            // Only from the atoms the step before added.
            let edge = last..reached.len();
            last = reached.len();
            for at in edge.map(|i| reached[i]).collect::<Vec<_>>() {
                let next = self.bonds.iter().filter_map(|(a, b)| match at {
                    _ if at == *a => Some(*b),
                    _ if at == *b => Some(*a),
                    _ => None,
                });
                for to in next.collect::<Vec<_>>() {
                    if !reached.contains(&to) {
                        reached.push(to);
                    }
                }
            }
        }
        reached
    }
}

fn with(problem: &Problem, i: usize, link: LinkSpec) -> Problem {
    let mut p = problem.clone();
    p.links[i] = link;
    p
}

/// The ways to read one link; just one if LSD can be told as it is.
fn choices(problem: &Problem, assignment: &Assignment, link: &LinkSpec) -> Vec<LinkSpec> {
    let carries = |i: &usize| assignment.hydrogens.get(*i).is_some_and(|h| *h > 0);
    let class = |side: &[usize]| {
        let class = side.first().and_then(|i| problem.atoms.get(*i)).and_then(|a| a.class);
        class.is_some() && problem.atoms.iter().enumerate().all(|(i, a)| (a.class == class) == side.contains(&i))
    };
    let b: Vec<usize> = link.b.iter().copied().filter(carries).collect();
    let a: Vec<usize> = link.a.iter().copied().filter(|i| link.kind != LinkKind::Cosy || carries(i)).collect();
    let one_side = b.len() <= 1 || (link.kind == LinkKind::Cosy && a.len() == 1);
    let equivalent = class(&link.b) && (link.a.len() == 1 || class(&link.a));
    let mut list = vec![link.clone()];
    if !one_side && !equivalent {
        list = b.iter().map(|b| LinkSpec { b: vec![*b], ..link.clone() }).collect();
    }
    // Sets hold four atoms.
    let quarters = |l: &LinkSpec| -> Vec<LinkSpec> {
        let long = |side: &[usize]| side.len() > MOST_IN_SET;
        match (long(&l.a), long(&l.b)) {
            (true, false) if l.b.len() == 1 => {
                l.a.chunks(MOST_IN_SET).map(|a| LinkSpec { a: a.to_vec(), ..l.clone() }).collect()
            }
            (false, true) if l.a.len() == 1 && l.kind == LinkKind::Cosy => {
                l.b.chunks(MOST_IN_SET).map(|b| LinkSpec { b: b.to_vec(), ..l.clone() }).collect()
            }
            _ => vec![l.clone()],
        }
    };
    list.iter().flat_map(quarters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::{AtomSpec, BondSpec};

    /// A chain of CH2 groups with the bonds given and one HMBC correlation for each pair.
    fn chain(bonds: &[(usize, usize)], links: &[(usize, usize)], long_range: u8) -> (Problem, Assignment) {
        let atom = |i: usize| AtomSpec {
            element: "C".into(),
            label: format!("C{i}"),
            shift: None,
            hydrogens: vec![2],
            hybrid: vec![3],
            charge: 0,
            valence: None,
            or_valences: Vec::new(),
            class: None,
        };
        let link = |(i, (a, b)): (usize, &(usize, usize))| LinkSpec {
            id: format!("l{i}"),
            kind: LinkKind::Hmbc,
            a: vec![*a],
            b: vec![*b],
            used: true,
            reach: None,
        };
        let problem = Problem {
            atoms: (0..6).map(atom).collect(),
            links: links.iter().enumerate().map(link).collect(),
            bonds: bonds.iter().map(|(a, b)| BondSpec { id: format!("b{a}"), a: *a, b: *b }).collect(),
            long_range,
            long_range_reach: 4,
            ..Problem::default()
        };
        (problem, Assignment { hydrogens: vec![2; 6], hybrid: vec![3; 6] })
    }

    fn reaches(p: &Problem) -> String {
        let one = |l: &LinkSpec| l.reach.map_or("-".to_owned(), |(a, b)| format!("{a}{b}"));
        format!("{}:{}", p.long_range, p.links.iter().map(one).collect::<Vec<_>>().join(" "))
    }

    #[test]
    fn every_choice_of_exceptions_belongs_to_exactly_one_part() {
        let (p, all) = chain(&[], &[(0, 1), (0, 2), (0, 3)], 2);
        let parts = split(&p, &all).unwrap_or_default();
        let told: Vec<String> = parts.iter().map(reaches).collect();
        assert_eq!(told, ["0:- - -", "1:44 - -", "1:23 44 -", "1:23 23 44"]);
        // What is left of the tolerance is split the same way.
        let again: Vec<String> = split(&parts[1], &all).unwrap_or_default().iter().map(reaches).collect();
        assert_eq!(again, ["0:44 - -", "0:44 44 -", "0:44 23 44"]);
        assert_eq!(split(&parts[0], &all), None);
    }

    #[test]
    fn what_given_bonds_keep_short_is_no_exception() {
        // 0-1-2-3: up to two bonds between the carbons are within the usual reach of HMBC, three are not.
        for bonds in [[(0, 1), (1, 2), (2, 3)], [(2, 3), (1, 2), (0, 1)], [(1, 0), (3, 2), (2, 1)]] {
            let (p, all) = chain(&bonds, &[(0, 1), (0, 2), (0, 3), (3, 0), (4, 5)], 1);
            let told: Vec<String> = split(&p, &all).unwrap_or_default().iter().map(reaches).collect();
            assert_eq!(told, ["0:- - - - -", "0:- - 44 - -", "0:- - 23 44 -", "0:- - 23 23 44"], "{bonds:?}");
        }
    }
}
