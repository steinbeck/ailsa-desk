//! Checking finished structures against the problem, exactly as stated.
//!
//! An engine may receive a weaker statement than the problem makes (see [`crate::lsd::Input::weakened`]). What it
//! returns is checked here, so that a candidate always satisfies the whole problem.

use crate::graph::{Distances, FAR, Structure};
use crate::problem::{AtomSet, Count, LinkSpec, Problem};
use serde::{Deserialize, Serialize};

/// Why a structure does not belong to the solutions.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Violation {
    /// A used link is outside its own reach.
    Link {
        id: String,
    },
    /// More links than allowed are longer than usual.
    TooManyLong,
    Rule {
        id: String,
    },
    Fragment {
        id: String,
    },
    Ring {
        size: u8,
    },
    Bond {
        id: String,
    },
}

/// Bonds between the coupled nuclei of a link in a structure: the pair of atoms that suits the link best.
///
/// `None` if the structure does not know the atoms of the problem or they are not connected.
pub fn span(link: &LinkSpec, distances: &Distances) -> Option<u8> {
    let (least, most) = link.effective_reach();
    let outside = link.kind.outside();
    link.a
        .iter()
        .flat_map(|a| link.b.iter().map(move |b| (*a, *b)))
        .filter(|(a, b)| a != b || link.kind == crate::problem::LinkKind::OneBond)
        .map(|(a, b)| distances.between(a, b))
        .filter(|d| *d != FAR)
        .map(|d| d.saturating_add(outside))
        // Within reach counts most, then the smallest excess.
        .min_by_key(|d| (!(least..=most).contains(d), *d))
}

fn within(link: &LinkSpec, distances: &Distances, reach: (u8, u8)) -> bool {
    span(link, distances).is_some_and(|d| (reach.0..=reach.1).contains(&d))
}

/// The first violation found, or `None` if the structure satisfies the problem.
pub fn violation(problem: &Problem, structure: &Structure) -> Option<Violation> {
    for size in &problem.forbidden_rings {
        if structure.has_ring_of(*size) {
            return Some(Violation::Ring { size: *size });
        }
    }
    for fragment in &problem.fragments {
        if structure.contains(fragment) != fragment.required {
            return Some(Violation::Fragment { id: fragment.id.clone() });
        }
    }
    if !structure.assigned {
        return None;
    }
    let distances = structure.distances();
    for bond in &problem.bonds {
        if distances.between(bond.a, bond.b) != 1 {
            return Some(Violation::Bond { id: bond.id.clone() });
        }
    }
    let mut long = 0u8;
    for link in problem.links.iter().filter(|l| l.used) {
        if within(link, &distances, link.effective_reach()) {
            continue;
        }
        // Only links without a reach of their own may use the general tolerance.
        let (least, _) = link.effective_reach();
        let stretched = (least, problem.long_range_reach.max(least));
        if link.reach.is_none() && problem.long_range > 0 && within(link, &distances, stretched) {
            long += 1;
            if long > problem.long_range {
                return Some(Violation::TooManyLong);
            }
        } else {
            return Some(Violation::Link { id: link.id.clone() });
        }
    }
    let near = structure.neighbours();
    for rule in &problem.rules {
        for atom in &rule.atoms {
            let among = near
                .get(*atom)
                .map_or(0, |list| list.iter().filter(|(to, _)| belongs(structure, &near, *to, &rule.of)).count());
            let n = usize::from(rule.n);
            let fine = match rule.count {
                Count::Exactly => among == n,
                Count::AtLeast => among >= n,
                Count::AtMost => among <= n,
            };
            if !fine {
                return Some(Violation::Rule { id: rule.id.clone() });
            }
        }
    }
    None
}

fn belongs(s: &Structure, near: &[Vec<(usize, u8)>], atom: usize, set: &AtomSet) -> bool {
    let Some(node) = s.nodes.get(atom) else { return false };
    match set {
        AtomSet::Atoms(list) => list.contains(&atom),
        AtomSet::Element(e) => node.element == *e,
        AtomSet::Hybrid(h) => s.hybrid(near, atom) == *h,
        AtomSet::CarbonWithHydrogens(n) => node.element == "C" && node.hydrogens == *n,
    }
}
