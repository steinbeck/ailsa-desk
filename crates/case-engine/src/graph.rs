//! Finished structures and the questions asked of them: distances, rings, identity, substructures.

use crate::problem::{Assignment, FragmentSpec, Problem};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Node {
    pub element: String,
    pub hydrogens: u8,
    pub charge: i8,
}

/// A molecule without hydrogen atoms. If it came from an engine that knows the atoms of the problem, node `i` is atom `i`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Structure {
    pub nodes: Vec<Node>,
    /// Pairs of nodes, smaller first, with the bond order 1, 2 or 3; sorted.
    pub bonds: Vec<(usize, usize, u8)>,
    /// Node `i` is atom `i` of the problem.
    pub assigned: bool,
}

pub const FAR: u8 = u8::MAX;

impl Structure {
    pub fn new(nodes: Vec<Node>, bonds: impl IntoIterator<Item = (usize, usize, u8)>, assigned: bool) -> Self {
        let mut bonds: Vec<_> = bonds.into_iter().map(|(a, b, o)| (a.min(b), a.max(b), o)).collect();
        bonds.sort_unstable();
        bonds.dedup();
        Self { nodes, bonds, assigned }
    }

    /// Structure from the assignment of a combination and a list of bonds.
    pub fn of(problem: &Problem, assignment: &Assignment, bonds: impl IntoIterator<Item = (usize, usize, u8)>) -> Self {
        let nodes = problem
            .atoms
            .iter()
            .zip(&assignment.hydrogens)
            .map(|(a, h)| Node { element: a.element.clone(), hydrogens: *h, charge: a.charge })
            .collect();
        Self::new(nodes, bonds, true)
    }

    pub fn neighbours(&self) -> Vec<Vec<(usize, u8)>> {
        let mut list = vec![Vec::new(); self.nodes.len()];
        for &(a, b, order) in &self.bonds {
            if a < list.len() && b < list.len() {
                list[a].push((b, order));
                list[b].push((a, order));
            }
        }
        list
    }

    /// Bonds on the shortest way between any two atoms; [`FAR`] if there is none.
    pub fn distances(&self) -> Distances {
        let n = self.nodes.len();
        let near = self.neighbours();
        let mut table = vec![FAR; n * n];
        let mut queue = VecDeque::new();
        for start in 0..n {
            table[start * n + start] = 0;
            queue.push_back(start);
            while let Some(at) = queue.pop_front() {
                let next = table[start * n + at].saturating_add(1);
                for &(to, _) in &near[at] {
                    if table[start * n + to] == FAR {
                        table[start * n + to] = next;
                        queue.push_back(to);
                    }
                }
            }
        }
        Distances { n, table }
    }

    /// Is there a closed path of `size` atoms? Chords do not matter: naphthalene has one of 10.
    pub fn has_ring_of(&self, size: u8) -> bool {
        // A ring of this size exists if some path of `size` atoms closes; chords do not matter (LSD's filters agree).
        let near = self.neighbours();
        let size = usize::from(size);
        (0..self.nodes.len()).any(|start| {
            let mut path = vec![start];
            closes(&near, &mut path, size)
        })
    }

    /// Hybridisation counted as LSD does: 3 without double bonds, 2 with one, 1 with a triple bond or two double bonds.
    pub fn hybrid(&self, near: &[Vec<(usize, u8)>], atom: usize) -> u8 {
        let pi: u8 = near.get(atom).map_or(0, |list| list.iter().map(|(_, o)| o.saturating_sub(1)).sum());
        3u8.saturating_sub(pi).max(1)
    }

    /// Identity of the constitution: equal for two structures exactly if one can be renumbered into the other.
    ///
    /// Bond orders are left out on purpose. With the hydrogens of every atom fixed, different placements of the double
    /// bonds are resonance forms (or, as in cyclobutadiene, bond-shift isomers that NMR does not hold apart).
    pub fn identity(&self) -> String {
        canonical(self, None)
    }

    /// Can the structure be renumbered into itself so that each of these atoms takes the place of each other one?
    /// Bond orders are left out, as for [`Self::identity`]: positions 2 and 6 of toluene are equivalent.
    pub fn equivalent(&self, atoms: &[usize]) -> bool {
        let Some((first, others)) = atoms.split_first() else { return true };
        if atoms.iter().any(|i| *i >= self.nodes.len()) {
            return false;
        }
        let near = self.neighbours();
        let mut colours = first_colours(self, None);
        refine(&near, &mut colours);
        // Different surroundings settle most cases; equal ones have to be looked at closely.
        others.iter().all(|i| colours[*i] == colours[*first])
            && (others.is_empty() || {
                let one = canonical(self, Some(*first));
                others.iter().all(|i| canonical(self, Some(*i)) == one)
            })
    }

    pub fn contains(&self, fragment: &FragmentSpec) -> bool {
        find_fragment(self, fragment)
    }
}

fn closes(near: &[Vec<(usize, u8)>], path: &mut Vec<usize>, size: usize) -> bool {
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else { return false };
    if path.len() == size {
        return near[last].iter().any(|(to, _)| *to == first);
    }
    for i in 0..near[last].len() {
        let to = near[last][i].0;
        // Every ring is found from its smallest atom.
        if to > first && !path.contains(&to) {
            path.push(to);
            if closes(near, path, size) {
                return true;
            }
            path.pop();
        }
    }
    false
}

pub struct Distances {
    n: usize,
    table: Vec<u8>,
}

impl Distances {
    pub fn between(&self, a: usize, b: usize) -> u8 {
        if a < self.n && b < self.n { self.table[a * self.n + b] } else { FAR }
    }
}

/// Splits cells of equal colour until neighbours no longer tell members of a cell apart.
fn refine(near: &[Vec<(usize, u8)>], colours: &mut [u32]) {
    let mut classes = distinct(colours);
    loop {
        let mut keys: Vec<(u32, Vec<u32>, usize)> = (0..colours.len())
            .map(|i| {
                let mut around: Vec<u32> = near[i].iter().map(|(j, _)| colours[*j]).collect();
                around.sort_unstable();
                (colours[i], around, i)
            })
            .collect();
        keys.sort_unstable();
        let mut next = 0;
        for k in 0..keys.len() {
            if k > 0 && (keys[k].0, &keys[k].1) != (keys[k - 1].0, &keys[k - 1].1) {
                next = u32::try_from(k).unwrap_or(u32::MAX);
            }
            colours[keys[k].2] = next;
        }
        let now = distinct(colours);
        if now == classes {
            return;
        }
        classes = now;
    }
}

fn distinct(colours: &[u32]) -> usize {
    let mut sorted = colours.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.len()
}

/// A number for each kind of node: element, hydrogens, charge, and whether it is the marked one.
fn first_colours(s: &Structure, marked: Option<usize>) -> Vec<u32> {
    let kind = |i: usize| (s.nodes[i].element.as_str(), s.nodes[i].hydrogens, s.nodes[i].charge, marked == Some(i));
    let mut kinds: Vec<_> = (0..s.nodes.len()).map(kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    let number = |i: usize| u32::try_from(kinds.binary_search(&kind(i)).unwrap_or(0)).unwrap_or(0);
    (0..s.nodes.len()).map(number).collect()
}

fn canonical(s: &Structure, marked: Option<usize>) -> String {
    let near = s.neighbours();
    let mut colours = first_colours(s, marked);
    refine(&near, &mut colours);
    let mut best: Option<Vec<(u32, u32)>> = None;
    let mut order: Vec<u32> = Vec::new();
    let mut budget = 20_000u32;
    individualise(&near, &colours, &mut best, &mut order, &mut budget);
    // Atoms in canonical order, then bonds between their positions.
    let mut text = String::new();
    let mut place: Vec<(u32, usize)> = order.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    place.sort_unstable();
    for (_, i) in &place {
        let n = &s.nodes[*i];
        text.push_str(&n.element);
        if n.hydrogens > 0 {
            text.push_str(&format!("h{}", n.hydrogens));
        }
        if n.charge != 0 {
            text.push_str(&format!("{:+}", n.charge));
        }
        if marked == Some(*i) {
            text.push('!');
        }
        text.push('.');
    }
    for (a, b) in best.unwrap_or_default() {
        text.push_str(&format!("{a}-{b},"));
    }
    text
}

/// Tries every member of the first undecided cell and keeps the smallest list of bonds.
fn individualise(
    near: &[Vec<(usize, u8)>],
    colours: &[u32],
    best: &mut Option<Vec<(u32, u32)>>,
    order: &mut Vec<u32>,
    budget: &mut u32,
) {
    if *budget == 0 {
        return;
    }
    *budget -= 1;
    let mut cells: Vec<(u32, usize)> = colours.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    cells.sort_unstable();
    let undecided = cells.windows(2).find(|w| w[0].0 == w[1].0).map(|w| w[0].0);
    let Some(cell) = undecided else {
        let mut bonds: Vec<(u32, u32)> = near
            .iter()
            .enumerate()
            .flat_map(|(i, list)| list.iter().map(move |(j, _)| (i, *j)))
            .filter(|(i, j)| i < j)
            .map(|(i, j)| (colours[i].min(colours[j]), colours[i].max(colours[j])))
            .collect();
        bonds.sort_unstable();
        if best.as_ref().is_none_or(|b| bonds < *b) {
            *best = Some(bonds);
            *order = colours.to_vec();
        }
        return;
    };
    let members: Vec<usize> = cells.iter().filter(|c| c.0 == cell).map(|c| c.1).collect();
    let mut tried: Vec<&Vec<(usize, u8)>> = Vec::new();
    for &chosen in &members {
        // Twins (the same neighbours, such as two methyl groups on one carbon) give the same result.
        if tried.contains(&&near[chosen]) {
            continue;
        }
        tried.push(&near[chosen]);
        // The chosen one keeps the colour, the rest of the cell moves behind it.
        let mut next = colours.to_vec();
        for &other in &members {
            if other != chosen {
                next[other] = cell + 1;
            }
        }
        refine(near, &mut next);
        individualise(near, &next, best, order, budget);
    }
}

/// Bonds in six-membered rings of alternating double bonds: single and double are interchangeable there.
fn alternating(s: &Structure, near: &[Vec<(usize, u8)>]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let flat = |i: usize| s.hybrid(near, i) == 2;
    for a in (0..s.nodes.len()).filter(|i| flat(*i)) {
        let mut path = vec![a];
        rings_of_six(near, &flat, &mut path, &mut |ring| {
            for k in 0..6 {
                let (x, y) = (ring[k], ring[(k + 1) % 6]);
                found.push((x.min(y), x.max(y)));
            }
        });
    }
    found.sort_unstable();
    found.dedup();
    found
}

fn rings_of_six(
    near: &[Vec<(usize, u8)>],
    flat: &impl Fn(usize) -> bool,
    path: &mut Vec<usize>,
    report: &mut impl FnMut(&[usize]),
) {
    let (first, last) = (path[0], path[path.len() - 1]);
    if path.len() == 6 {
        let doubles =
            (0..6).filter(|k| near[path[*k]].iter().any(|(to, o)| *to == path[(k + 1) % 6] && *o == 2)).count();
        if near[last].iter().any(|(to, _)| *to == first) && doubles == 3 {
            report(path);
        }
        return;
    }
    for i in 0..near[last].len() {
        let to = near[last][i].0;
        if to > first && flat(to) && !path.contains(&to) {
            path.push(to);
            rings_of_six(near, flat, path, report);
            path.pop();
        }
    }
}

fn find_fragment(s: &Structure, fragment: &FragmentSpec) -> bool {
    let near = s.neighbours();
    let loose = alternating(s, &near);
    let hybrids: Vec<u8> = (0..s.nodes.len()).map(|i| s.hybrid(&near, i)).collect();
    let fits = |f: usize, i: usize| {
        let want = &fragment.atoms[f];
        want.element.as_ref().is_none_or(|e| *e == s.nodes[i].element)
            && (want.hybrid.is_empty() || want.hybrid.contains(&hybrids[i]))
            && (want.hydrogens.is_empty() || want.hydrogens.contains(&s.nodes[i].hydrogens))
            && (!s.assigned || want.is.is_none_or(|a| a == i))
    };
    let bonded = |i: usize, j: usize, order: u8| {
        near[i].iter().any(|(to, o)| {
            *to == j && (order == 0 || order == *o || (order < 3 && loose.contains(&(i.min(j), i.max(j)))))
        })
    };
    // Visit the fragment's atoms so that each one (but the first) touches an earlier one.
    let mut visit: Vec<usize> = Vec::new();
    while visit.len() < fragment.atoms.len() {
        let next = (0..fragment.atoms.len())
            .filter(|f| !visit.contains(f))
            .find(|f| {
                fragment.bonds.iter().any(|(a, b, _)| (a == f && visit.contains(b)) || (b == f && visit.contains(a)))
            })
            .or_else(|| (0..fragment.atoms.len()).find(|f| !visit.contains(f)));
        let Some(next) = next else { break };
        visit.push(next);
    }
    let mut placed: Vec<Option<usize>> = vec![None; fragment.atoms.len()];
    place(&visit, 0, &mut placed, s.nodes.len(), &fits, &|f, i, placed: &[Option<usize>]| {
        fragment.bonds.iter().all(|&(a, b, order)| {
            let other = if a == f {
                b
            } else if b == f {
                a
            } else {
                return true;
            };
            placed[other].is_none_or(|j| bonded(i, j, order))
        })
    })
}

fn place(
    visit: &[usize],
    depth: usize,
    placed: &mut Vec<Option<usize>>,
    n: usize,
    fits: &impl Fn(usize, usize) -> bool,
    joins: &impl Fn(usize, usize, &[Option<usize>]) -> bool,
) -> bool {
    let Some(&f) = visit.get(depth) else { return true };
    for i in 0..n {
        if !placed.contains(&Some(i)) && fits(f, i) && joins(f, i, placed) {
            placed[f] = Some(i);
            if place(visit, depth + 1, placed, n, fits, joins) {
                return true;
            }
            placed[f] = None;
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::problem::FragmentAtom;
    use proptest::prelude::*;

    fn carbon(h: u8) -> Node {
        Node { element: "C".into(), hydrogens: h, charge: 0 }
    }

    fn ring(n: usize, h: u8, orders: &[u8]) -> Structure {
        Structure::new(vec![carbon(h); n], (0..n).map(|i| (i, (i + 1) % n, orders[i % orders.len()])), false)
    }

    fn fragment(elements: &[&str], bonds: &[(usize, usize, u8)]) -> FragmentSpec {
        FragmentSpec {
            id: "f1".into(),
            name: String::new(),
            required: true,
            atoms: elements
                .iter()
                .map(|e| FragmentAtom {
                    element: (*e != "*").then(|| (*e).to_owned()),
                    hybrid: vec![],
                    hydrogens: vec![],
                    is: None,
                })
                .collect(),
            bonds: bonds.to_vec(),
        }
    }

    #[test]
    fn resonance_forms_are_one_structure() {
        assert_eq!(ring(6, 1, &[1, 2]).identity(), ring(6, 1, &[2, 1]).identity());
        assert_ne!(ring(6, 1, &[1, 2]).identity(), ring(6, 2, &[1]).identity());
    }

    #[test]
    fn two_triangles_are_not_a_hexagon() {
        // Every atom sees the same surroundings in both, so refinement alone cannot tell them apart.
        let hexagon = ring(6, 2, &[1]);
        let mut bonds = Vec::new();
        for t in [0, 3] {
            bonds.extend([(t, t + 1, 1), (t + 1, t + 2, 1), (t, t + 2, 1)]);
        }
        let triangles = Structure::new(vec![carbon(2); 6], bonds, false);
        assert_ne!(hexagon.identity(), triangles.identity());
    }

    #[test]
    fn equivalent_atoms_are_recognised() {
        // Toluene: ring 0-5, methyl 6 at 0, with fixed double bonds.
        let mut toluene = ring(6, 1, &[1, 2]);
        toluene.nodes[0].hydrogens = 0;
        toluene.nodes.push(carbon(3));
        toluene.bonds.push((0, 6, 1));
        assert!(toluene.equivalent(&[1, 5]) && toluene.equivalent(&[2, 4]) && toluene.equivalent(&[3]));
        assert!(!toluene.equivalent(&[1, 2]) && !toluene.equivalent(&[1, 3, 5]) && !toluene.equivalent(&[9]));
        // A hexagon beside two triangles: every atom has the same surroundings, but they are not equivalent.
        let mut bonds: Vec<(usize, usize, u8)> = (0..6).map(|i| (i, (i + 1) % 6, 1)).collect();
        for t in [6, 9] {
            bonds.extend([(t, t + 1, 1), (t + 1, t + 2, 1), (t, t + 2, 1)]);
        }
        let mixed = Structure::new(vec![carbon(2); 12], bonds, false);
        assert!(mixed.equivalent(&[0, 3]) && mixed.equivalent(&[6, 10]) && !mixed.equivalent(&[0, 6]));
    }

    #[test]
    fn rings_are_found() {
        let hexagon = ring(6, 2, &[1]);
        assert!(hexagon.has_ring_of(6) && !hexagon.has_ring_of(3) && !hexagon.has_ring_of(5));
        let bicycle = Structure::new(vec![carbon(2); 6], (0..6).map(|i| (i, (i + 1) % 6, 1)).chain([(0, 3, 1)]), false);
        assert!(bicycle.has_ring_of(4) && !bicycle.has_ring_of(3));
    }

    #[test]
    fn distances_count_bonds() {
        let d = ring(6, 2, &[1]).distances();
        assert_eq!((d.between(0, 0), d.between(0, 3), d.between(1, 5)), (0, 3, 2));
        let apart = Structure::new(vec![carbon(4); 2], [], false);
        assert_eq!(apart.distances().between(0, 1), FAR);
    }

    #[test]
    fn substructures_respect_orders_and_resonance() {
        let benzene = ring(6, 1, &[1, 2]);
        assert!(benzene.contains(&fragment(&["C", "C", "C"], &[(0, 1, 2), (1, 2, 1)])));
        // The same fragment turned by one bond: only possible because the ring is alternating.
        assert!(
            benzene.contains(&fragment(&["C"; 6], &[(0, 1, 2), (1, 2, 1), (2, 3, 2), (3, 4, 1), (4, 5, 2), (0, 5, 1)]))
        );
        assert!(!benzene.contains(&fragment(&["C", "O"], &[(0, 1, 0)])));
        assert!(!ring(5, 2, &[1]).contains(&fragment(&["C", "C"], &[(0, 1, 2)])));
        assert!(ring(5, 2, &[1]).contains(&fragment(&["*", "*"], &[(0, 1, 0)])));
    }

    proptest! {
        /// Renumbering never changes the identity.
        #[test]
        fn identity_ignores_numbering(
            n in 2usize..14,
            seeds in prop::collection::vec((any::<u16>(), any::<u16>()), 1..24),
            shuffle in prop::collection::vec(any::<u32>(), 14),
        ) {
            let nodes: Vec<Node> = (0..n)
                .map(|i| Node { element: if i % 5 == 4 { "O" } else { "C" }.into(), hydrogens: u8::try_from(i % 3).unwrap(), charge: 0 })
                .collect();
            let mut bonds: Vec<(usize, usize, u8)> = (1..n).map(|i| (i, usize::from(seeds[i % seeds.len()].0) % i, 1)).collect();
            bonds.extend(seeds.iter().map(|(a, b)| (usize::from(*a) % n, usize::from(*b) % n, 1)).filter(|(a, b, _)| a != b));
            let original = Structure::new(nodes.clone(), bonds.clone(), false);
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by_key(|i| shuffle[*i]);
            let mut moved = nodes.clone();
            for (old, node) in nodes.iter().enumerate() {
                moved[order[old]] = node.clone();
            }
            let renumbered = Structure::new(moved, bonds.iter().map(|(a, b, o)| (order[*a], order[*b], *o)), false);
            prop_assert_eq!(original.identity(), renumbered.identity());
        }
    }
}
