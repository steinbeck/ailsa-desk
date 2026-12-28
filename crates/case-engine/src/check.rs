//! Checking finished structures against the problem, exactly as stated.
//!
//! An engine may receive a weaker statement than the problem makes (see [`crate::engine::Input::weakened`]). What it
//! returns is checked here, so that a candidate always satisfies the whole problem.

use crate::formula::group;
use crate::graph::{Distances, FAR, Structure};
use crate::problem::{AtomSet, Count, LinkKind, LinkSpec, Problem, RuleSpec, Statement};
use serde::{Deserialize, Serialize};

/// Why a structure does not belong to the solutions.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Violation {
    /// The atoms are not those of the problem: other numbers of CH3, CH2, sp2 carbons ... Only for structures without
    /// assigned atoms.
    Atoms,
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
    /// Atoms that should be equivalent are not.
    Symmetry {
        class: u32,
    },
    Bond {
        id: String,
    },
    /// More bonds than usual at an atom of this element, but not as in a sulfoxide, a sulfone, an N-oxide, a nitro group or
    /// P=O.
    Valence {
        element: String,
    },
}

/// Bonds between the coupled nuclei of a link in a structure: the pair of atoms that suits the link best.
///
/// `None` if the structure does not know the atoms of the problem, if they are not connected, or if none of the atoms
/// that should carry the proton has one.
pub fn span(link: &LinkSpec, structure: &Structure, distances: &Distances) -> Option<u8> {
    if !structure.assigned {
        return None;
    }
    let (least, most) = link.effective_reach();
    let outside = link.kind.outside();
    let carries = |i: usize| structure.nodes.get(i).is_some_and(|n| n.hydrogens > 0);
    link.a
        .iter()
        .flat_map(|a| link.b.iter().map(move |b| (*a, *b)))
        .filter(|(a, b)| a != b || link.kind == LinkKind::OneBond)
        .filter(|(a, b)| carries(*b) && (link.kind != LinkKind::Cosy || carries(*a)))
        .map(|(a, b)| distances.between(a, b))
        .filter(|d| *d != FAR)
        .map(|d| d.saturating_add(outside))
        // Within reach counts most, then the smallest excess.
        .min_by_key(|d| (!(least..=most).contains(d), *d))
}

/// How a link fits a structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    Within,
    /// Longer than usual, but covered by the general tolerance.
    Long,
    No,
}

fn fit(problem: &Problem, link: &LinkSpec, structure: &Structure, distances: &Distances) -> Fit {
    let (least, most) = link.effective_reach();
    match span(link, structure, distances) {
        Some(d) if (least..=most).contains(&d) => Fit::Within,
        // Only links without a reach of their own may use the general tolerance.
        Some(d)
            if link.reach.is_none()
                && problem.long_range > 0
                && (least..=problem.long_range_reach.max(least)).contains(&d) =>
        {
            Fit::Long
        }
        _ => Fit::No,
    }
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
    let near = structure.neighbours();
    if let Some(element) = no_group(structure, &near) {
        return Some(Violation::Valence { element });
    }
    if !structure.assigned {
        return (!has_the_atoms(problem, structure)).then_some(Violation::Atoms);
    }
    let distances = structure.distances();
    for bond in &problem.bonds {
        if distances.between(bond.a, bond.b) != 1 {
            return Some(Violation::Bond { id: bond.id.clone() });
        }
    }
    let mut long = 0u8;
    for link in problem.links.iter().filter(|l| l.used) {
        match fit(problem, link, structure, &distances) {
            Fit::Within => {}
            Fit::Long => {
                long += 1;
                if long > problem.long_range {
                    return Some(Violation::TooManyLong);
                }
            }
            Fit::No => return Some(Violation::Link { id: link.id.clone() }),
        }
    }
    if let Some((class, _)) = problem.classes().into_iter().find(|(_, atoms)| !structure.equivalent(atoms)) {
        return Some(Violation::Symmetry { class });
    }
    let broken = problem.rules.iter().find(|rule| !satisfies(structure, &near, rule));
    broken.map(|rule| Violation::Rule { id: rule.id.clone() })
}

/// The element of an atom with an unusual number of bonds whose double bonds do not make it a sulfoxide, a sulfone, an
/// N-oxide, a nitro group or P=O.
fn no_group(structure: &Structure, near: &[Vec<(usize, u8)>]) -> Option<String> {
    let odd = structure.nodes.iter().zip(near).find(|(node, near)| {
        let bonds = near.iter().map(|b| b.1).sum::<u8>().saturating_add(node.hydrogens);
        node.charge == 0
            && group(&node.element, bonds).is_some_and(|(partners, least)| {
                let to = |i: usize| structure.nodes.get(i).is_some_and(|n| partners.contains(&n.element.as_str()));
                near.iter().filter(|(i, order)| *order == 2 && to(*i)).count() < usize::from(least)
            })
    });
    odd.map(|(node, _)| node.element.clone())
}

/// Every statement a structure violates, each taken for itself. A link longer than usual is listed even if the general
/// tolerance would cover it. The rule about bridgeheads and lines written by hand cannot be checked and are never listed.
pub fn violated(problem: &Problem, structure: &Structure) -> Vec<Statement> {
    let rings = problem.forbidden_rings.iter().filter(|size| structure.has_ring_of(**size));
    let mut list: Vec<Statement> = rings.map(|size| Statement::Ring { size: *size }).collect();
    let fragments = problem.fragments.iter().filter(|f| structure.contains(f) != f.required);
    list.extend(fragments.map(|f| Statement::Fragment { id: f.id.clone() }));
    let near = structure.neighbours();
    list.extend(no_group(structure, &near).map(|element| Statement::Valence { element }));
    if !structure.assigned {
        return list;
    }
    let classes = problem.classes().into_iter().filter(|(_, atoms)| !structure.equivalent(atoms));
    list.extend(classes.map(|(class, _)| Statement::Equivalent { class }));
    let distances = structure.distances();
    let rules = problem.rules.iter().filter(|rule| !satisfies(structure, &near, rule));
    list.extend(rules.map(|rule| Statement::Rule { id: rule.id.clone() }));
    let bonds = problem.bonds.iter().filter(|b| distances.between(b.a, b.b) != 1);
    list.extend(bonds.map(|b| Statement::Bond { id: b.id.clone() }));
    let links = problem.links.iter().filter(|l| l.used && l.kind != LinkKind::OneBond);
    let links = links.filter(|l| fit(problem, l, structure, &distances) != Fit::Within);
    list.extend(links.map(|l| Statement::Link { id: l.id.clone() }));
    list
}

pub(crate) fn satisfies(structure: &Structure, near: &[Vec<(usize, u8)>], rule: &RuleSpec) -> bool {
    rule.atoms.iter().all(|atom| {
        let among = near
            .get(*atom)
            .map_or(0, |list| list.iter().filter(|(to, _)| belongs(structure, near, *to, &rule.of)).count());
        let n = usize::from(rule.n);
        match rule.count {
            Count::Exactly => among == n,
            Count::AtLeast => among >= n,
            Count::AtMost => among <= n,
        }
    })
}

/// Can the nodes be numbered so that each is one of the atoms of the problem, with one of its alternatives?
fn has_the_atoms(problem: &Problem, structure: &Structure) -> bool {
    let near = structure.neighbours();
    let fits: Vec<Vec<usize>> = (0..structure.nodes.len())
        .map(|i| {
            let node = &structure.nodes[i];
            let hybrid = structure.hybrid(&near, i);
            let same = problem.atoms.iter().enumerate().filter(|(_, a)| {
                a.element == node.element
                    && a.charge == node.charge
                    && a.hydrogens.contains(&node.hydrogens)
                    && a.hybrid.contains(&hybrid)
            });
            same.map(|(k, _)| k).collect()
        })
        .collect();
    let mut taken: Vec<Option<usize>> = vec![None; problem.atoms.len()];
    structure.nodes.len() == problem.atoms.len()
        && (0..fits.len()).all(|node| settle(node, &fits, &mut taken, &mut vec![false; problem.atoms.len()]))
}

/// Finds an atom for a node, moving others if necessary (augmenting path).
fn settle(node: usize, fits: &[Vec<usize>], taken: &mut [Option<usize>], seen: &mut [bool]) -> bool {
    for &atom in &fits[node] {
        if !std::mem::replace(&mut seen[atom], true) && taken[atom].is_none_or(|other| settle(other, fits, taken, seen))
        {
            taken[atom] = Some(node);
            return true;
        }
    }
    false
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::graph::Node;
    use crate::problem::AtomSpec;

    fn atom(element: &str, hydrogens: &[u8], hybrid: &[u8]) -> AtomSpec {
        AtomSpec {
            element: element.into(),
            label: element.into(),
            shift: None,
            hydrogens: hydrogens.to_vec(),
            hybrid: hybrid.to_vec(),
            charge: 0,
            valence: None,
            or_valences: Vec::new(),
            class: None,
        }
    }

    fn node(element: &str, hydrogens: u8) -> Node {
        Node { element: element.into(), hydrogens, charge: 0 }
    }

    #[test]
    fn a_proton_needs_an_atom_that_has_one() {
        // C-O-C-C with the proton "on atom 0 or atom 3". Atom 0 is close enough but has none here.
        let nodes = vec![node("C", 0), node("O", 0), node("C", 2), node("C", 3)];
        let near = Structure::new(nodes.clone(), [(0, 1, 1), (1, 2, 1), (2, 3, 1)], true);
        let link = LinkSpec {
            id: "l".into(),
            kind: LinkKind::Hmbc,
            a: vec![1],
            b: vec![0, 3],
            used: true,
            reach: Some((2, 2)),
        };
        assert_eq!(span(&link, &near, &near.distances()), Some(3));
        let problem = Problem { atoms: vec![], links: vec![link.clone()], ..Problem::default() };
        assert_eq!(violation(&problem, &near), Some(Violation::Link { id: "l".into() }));
        let mut carried = nodes;
        carried[0].hydrogens = 3;
        let carried = Structure::new(carried, near.bonds.clone(), true);
        assert_eq!(span(&link, &carried, &carried.distances()), Some(2));
    }

    #[test]
    fn atoms_without_names_are_compared_as_a_whole() {
        // Propanal: CH3-CH2-CH=O.
        let nodes = vec![node("O", 0), node("C", 1), node("C", 2), node("C", 3)];
        let propanal = Structure::new(nodes, [(0, 1, 2), (1, 2, 1), (2, 3, 1)], false);
        let with = |carbons: [AtomSpec; 3]| {
            let mut atoms = carbons.to_vec();
            atoms.push(atom("O", &[0, 1], &[2, 3]));
            violation(&Problem { atoms, ..Problem::default() }, &propanal)
        };
        assert_eq!(with([atom("C", &[3], &[3]), atom("C", &[2], &[3]), atom("C", &[1], &[2])]), None);
        // The first carbon could take the CH2, but the second needs it: only a matching finds that.
        assert_eq!(with([atom("C", &[2, 3], &[3]), atom("C", &[2], &[3]), atom("C", &[0, 1], &[2])]), None);
        // Acetone has two CH3 and none of the CH.
        let acetone = [atom("C", &[3], &[3]), atom("C", &[3], &[3]), atom("C", &[0], &[2])];
        assert_eq!(with(acetone), Some(Violation::Atoms));
    }
}
