//! Which measurement stands behind which part of a structure, and what one would expect to see and has not noted.

use crate::check::span;
use crate::graph::{Distances, Structure};
use crate::problem::{LinkKind, LinkSpec, Problem};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtomSupport {
    pub atom: usize,
    /// Used links that name the atom at one of their ends.
    pub ends: Vec<String>,
    /// Used links whose shortest way leads through it.
    pub inside: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondSupport {
    pub a: usize,
    pub b: usize,
    pub order: u8,
    /// Used links whose shortest way leads over this bond. If a link has several shortest ways, it counts for each.
    pub links: Vec<String>,
    /// Ids of bonds of the problem that demand it: an assumption, not a measurement.
    pub assumed: Vec<String>,
}

/// A coupling over two or three bonds the structure should show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expected {
    pub kind: LinkKind,
    pub a: usize,
    /// The atom with the proton.
    pub b: usize,
    /// Bonds between the nuclei.
    pub bonds: u8,
    /// Links for this pair that are not used. Empty: nothing was noted.
    pub held: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Support {
    pub atoms: Vec<AtomSupport>,
    pub bonds: Vec<BondSupport>,
    /// Expected couplings without a used link. A hint only: couplings close to 0 Hz give no signal.
    pub not_seen: Vec<Expected>,
}

impl Support {
    /// Atoms no used correlation names or passes through.
    pub fn unsupported_atoms(&self) -> impl Iterator<Item = &AtomSupport> {
        self.atoms.iter().filter(|a| a.ends.is_empty() && a.inside.is_empty())
    }

    /// Bonds no used correlation leads over. Some may be assumed.
    pub fn unsupported_bonds(&self) -> impl Iterator<Item = &BondSupport> {
        self.bonds.iter().filter(|b| b.links.is_empty())
    }
}

/// Traces the used correlations through one assignment of a candidate.
///
/// A correlation supports the bonds on the shortest way between its two atoms, if that is within its reach. The
/// attachment of protons (HSQC) says nothing about the skeleton and does not count. A structure without named atoms has
/// no support to speak of; the result is then empty.
pub fn support(problem: &Problem, structure: &Structure) -> Support {
    if !structure.assigned {
        return Support::default();
    }
    let distances = structure.distances();
    let mut found = Support {
        atoms: (0..structure.nodes.len())
            .map(|atom| AtomSupport { atom, ends: Vec::new(), inside: Vec::new() })
            .collect(),
        bonds: structure
            .bonds
            .iter()
            .map(|&(a, b, order)| {
                let same = problem.bonds.iter().filter(|x| (x.a.min(x.b), x.a.max(x.b)) == (a, b));
                BondSupport { a, b, order, links: Vec::new(), assumed: same.map(|x| x.id.clone()).collect() }
            })
            .collect(),
        not_seen: not_seen(problem, structure, &distances),
    };
    for link in problem.links.iter().filter(|l| l.used && l.kind != LinkKind::OneBond) {
        let (least, most) = link.effective_reach();
        let Some(bonds) = span(link, structure, &distances) else { continue };
        let tolerated = if link.reach.is_none() && problem.long_range > 0 { problem.long_range_reach } else { most };
        if !(least..=most.max(tolerated)).contains(&bonds) {
            continue;
        }
        let length = bonds - link.kind.outside();
        for (a, b) in ends(link, &distances, length) {
            for atom in &mut found.atoms {
                let list = if atom.atom == a || atom.atom == b {
                    &mut atom.ends
                } else if on_the_way(&distances, a, atom.atom, atom.atom, b, length) {
                    &mut atom.inside
                } else {
                    continue;
                };
                note(list, &link.id);
            }
            for bond in &mut found.bonds {
                if on_the_way(&distances, a, bond.a, bond.b, b, length.saturating_sub(1))
                    || on_the_way(&distances, a, bond.b, bond.a, b, length.saturating_sub(1))
                {
                    note(&mut bond.links, &link.id);
                }
            }
        }
    }
    found
}

fn note(list: &mut Vec<String>, id: &str) {
    if list.last().is_none_or(|last| last != id) {
        list.push(id.to_owned());
    }
}

/// The pairs of atoms of a link at the distance that counts for it.
fn ends(link: &LinkSpec, distances: &Distances, length: u8) -> Vec<(usize, usize)> {
    let pairs = link.a.iter().flat_map(|a| link.b.iter().map(move |b| (*a, *b)));
    pairs.filter(|(a, b)| a != b && distances.between(*a, *b) == length).collect()
}

/// Does a way of `length` bonds lead from `a` to `x` and on from `y` to `b`?
fn on_the_way(distances: &Distances, a: usize, x: usize, y: usize, b: usize, length: u8) -> bool {
    distances.between(a, x).saturating_add(distances.between(y, b)) == length
}

fn not_seen(problem: &Problem, structure: &Structure, distances: &Distances) -> Vec<Expected> {
    let n = structure.nodes.len().min(problem.atoms.len());
    let carbon = |i: usize| problem.atoms[i].element == "C";
    let proton = |i: usize| carbon(i) && structure.nodes[i].hydrogens > 0;
    // What is seen for one of several equivalent atoms is seen for all.
    let alike = |i: usize, j: usize| {
        i == j
            || (problem.atoms[i].class.is_some()
                && Some(problem.atoms[i].class) == problem.atoms.get(j).map(|a| a.class))
    };
    let names = |side: &[usize], i: usize| side.iter().any(|j| alike(i, *j));
    let mut list = Vec::new();
    for b in (0..n).filter(|b| proton(*b)) {
        for a in (0..n).filter(|a| *a != b && carbon(*a)) {
            let apart = distances.between(a, b);
            let hmbc = (apart == 1 || apart == 2).then_some((LinkKind::Hmbc, apart + 1));
            let cosy = (apart == 1 && a < b && proton(a) && !alike(a, b)).then_some((LinkKind::Cosy, 3));
            for (kind, bonds) in [hmbc, cosy].into_iter().flatten() {
                let mine = |l: &&LinkSpec| {
                    let there = names(&l.a, a) && names(&l.b, b);
                    l.kind == kind && (there || (kind == LinkKind::Cosy && names(&l.a, b) && names(&l.b, a)))
                };
                if problem.links.iter().filter(mine).all(|l| !l.used) {
                    let held = problem.links.iter().filter(mine).map(|l| l.id.clone()).collect();
                    list.push(Expected { kind, a, b, bonds, held });
                }
            }
        }
    }
    list
}
