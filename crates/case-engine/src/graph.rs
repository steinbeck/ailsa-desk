//! Finished structures and the questions asked of them: distances, rings, identity, substructures.

use crate::formula::group;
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

/// Whether the double bonds can be placed so that these bonds have these orders. Every atom keeps as many as it has: that is
/// another drawing of the same structure. `pi` holds what each atom gives to double and triple bonds.
fn can_be_drawn(near: &[Vec<(usize, u8)>], pi: &[u8], wanted: &[(usize, usize, u8)]) -> bool {
    let mut left = pi.to_vec();
    let mut settled: Vec<(usize, usize)> = Vec::new();
    for &(a, b, order) in wanted {
        let more = order - 1;
        if left[a] < more || left[b] < more {
            return false;
        }
        left[a] -= more;
        left[b] -= more;
        settled.push((a.min(b), a.max(b)));
    }
    // Only what is connected with these bonds can be drawn differently because of them; the rest stays.
    let mut touched: Vec<usize> = wanted.iter().flat_map(|w| [w.0, w.1]).filter(|i| pi[*i] > 0).collect();
    let mut next = 0;
    while let Some(&at) = touched.get(next) {
        next += 1;
        for &(to, _) in &near[at] {
            if pi[to] > 0 && !touched.contains(&to) {
                touched.push(to);
            }
        }
    }
    distribute(near, &touched, &mut left, &mut settled)
}

fn distribute(near: &[Vec<(usize, u8)>], atoms: &[usize], left: &mut [u8], settled: &mut Vec<(usize, usize)>) -> bool {
    let open = |settled: &[(usize, usize)], left: &[u8], i: usize| -> Vec<usize> {
        let free = |to: &usize| left[*to] > 0 && !settled.contains(&(i.min(*to), i.max(*to)));
        near[i].iter().map(|(to, _)| *to).filter(free).collect()
    };
    // The atom with the fewest ways first: most of the time there is just one.
    let waiting = atoms.iter().filter(|i| left[**i] > 0).map(|i| (*i, open(settled, left, *i)));
    let Some((atom, partners)) = waiting.min_by_key(|(_, partners)| partners.len()) else { return true };
    for to in partners {
        for more in (1..=left[atom].min(left[to])).rev() {
            left[atom] -= more;
            left[to] -= more;
            settled.push((atom.min(to), atom.max(to)));
            if distribute(near, atoms, left, settled) {
                return true;
            }
            settled.pop();
            left[atom] += more;
            left[to] += more;
        }
    }
    false
}

/// Bonds of aromatic rings: rings of five to seven atoms with six electrons that go around, each ring for itself. The answer
/// is the same for every placement of the double bonds. A carbon with an exocyclic double bond to O, S or N gives none (as in
/// a pyridone), O, S and an N without double bond give two. Systems that are aromatic only as a whole, such as azulene, are
/// not found.
fn aromatic(s: &Structure, near: &[Vec<(usize, u8)>]) -> Vec<(usize, usize)> {
    let double = |i: usize| near[i].iter().find(|(_, o)| *o == 2).map(|(to, _)| *to);
    let lone_pair = |i: usize| matches!(s.nodes[i].element.as_str(), "O" | "S" | "N") && s.nodes[i].charge == 0;
    let may = |i: usize| match s.hybrid(near, i) {
        2 => true,
        3 => lone_pair(i),
        _ => false,
    };
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for start in (0..s.nodes.len()).filter(|i| may(*i)) {
        small_rings(near, &may, &mut vec![start], &mut rings);
    }
    let electrons = |ring: &[usize], all: &[Vec<usize>]| -> Option<u8> {
        ring.iter()
            .map(|&i| match double(i) {
                None => Some(2),
                // Inside this ring or one fused to it.
                Some(to) if all.iter().any(|r| r.contains(&i) && r.contains(&to)) => Some(1),
                Some(to) if s.nodes[i].element == "C" && matches!(s.nodes[to].element.as_str(), "O" | "S" | "N") => {
                    Some(0)
                }
                Some(_) => None,
            })
            .sum()
    };
    loop {
        let good: Vec<Vec<usize>> = rings.iter().filter(|r| electrons(r, &rings) == Some(6)).cloned().collect();
        if good.len() == rings.len() {
            break;
        }
        // A ring that is none after all takes its support from its neighbours.
        rings = good;
    }
    let mut bonds: Vec<(usize, usize)> = rings
        .iter()
        .flat_map(|r| (0..r.len()).map(|k| (r[k], r[(k + 1) % r.len()])))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    bonds.sort_unstable();
    bonds.dedup();
    bonds
}

/// Rings of five to seven atoms that can lie flat, each once, starting at its smallest atom: no chord, and no bridge of
/// one or two atoms between opposite ones.
fn small_rings(
    near: &[Vec<(usize, u8)>],
    may: &impl Fn(usize) -> bool,
    path: &mut Vec<usize>,
    found: &mut Vec<Vec<usize>>,
) {
    let (first, last) = (path[0], path[path.len() - 1]);
    let joined = |a: usize, b: usize| near[a].iter().any(|(to, _)| *to == b);
    if path.len() >= 3 && joined(last, first) {
        // Closed; anything longer from here would have this bond as a chord. Of the two directions one is kept.
        let outside = |i: usize| near[i].iter().map(|(to, _)| *to).filter(|to| !path.contains(to));
        let bridged = |k: usize| {
            let (from, to) = (path[k], path[(k + 3) % path.len()]);
            outside(from).any(|a| joined(a, to) || outside(a).any(|b| joined(b, to)))
        };
        if path.len() >= 5 && path[1] < last && (path.len() == 5 || !(0..path.len()).any(bridged)) {
            found.push(path.clone());
        }
        return;
    }
    if path.len() == 7 {
        return;
    }
    for &(to, _) in &near[last] {
        let chord = path[1..path.len().max(2) - 1].iter().any(|p| joined(*p, to));
        if to > first && may(to) && !path.contains(&to) && !chord {
            path.push(to);
            small_rings(near, may, path, found);
            path.pop();
        }
    }
}

/// Order of a bond in a fragment that has to be part of an aromatic ring.
pub const AROMATIC: u8 = 4;

/// A structure in which N⁺–O⁻ and its like are double bonds, and what may be drawn with charges again.
struct Written {
    merged: Structure,
    /// Double bonds that are N⁺–O⁻ in another drawing: the atom that gets the positive charge, and its partner.
    apart: Vec<(usize, usize)>,
    /// How many of them each atom can have at a time.
    room: Vec<u8>,
}

/// The search writes a nitro group as N(=O)=O unless somebody gave the atoms their charges; drawings show N⁺ and O⁻. S=O and P=O are
/// drawn like that by everybody and have the other form only if the charges are in the project.
fn written(s: &Structure) -> Written {
    let mut merged = s.clone();
    let (mut apart, mut room) = (Vec::new(), vec![0; s.nodes.len()]);
    for bond in merged.bonds.iter_mut().filter(|b| b.2 == 1) {
        let (plus, minus) = if merged.nodes[bond.0].charge > 0 { (bond.0, bond.1) } else { (bond.1, bond.0) };
        let element = |i: usize| merged.nodes[i].element.as_str();
        let partners = group(element(plus), if element(plus) == "S" { 4 } else { 5 }).map_or(&[][..], |g| g.0);
        if merged.nodes[plus].charge > 0 && merged.nodes[minus].charge == -1 && partners.contains(&element(minus)) {
            bond.2 = 2;
            merged.nodes[plus].charge -= 1;
            merged.nodes[minus].charge = 0;
            apart.push((plus, minus));
            room[plus] += 1;
        }
    }
    let near = merged.neighbours();
    for (i, node) in merged.nodes.iter().enumerate().filter(|(_, n)| n.element == "N" && n.charge == 0) {
        if near[i].iter().map(|b| b.1).sum::<u8>() + node.hydrogens == 5 {
            let to_oxygen = near[i].iter().filter(|(to, order)| *order == 2 && merged.nodes[*to].element == "O");
            let new: Vec<_> = to_oxygen.map(|(to, _)| (i, *to)).filter(|pair| !apart.contains(pair)).collect();
            apart.extend(new);
            room[i] = 1;
        }
    }
    Written { merged, apart, room }
}

/// With N⁺–O⁻ where the search has N=O. Only so is the nitrogen of a pyridine N-oxide one of an aromatic ring.
fn with_charges(s: &Structure) -> Structure {
    let mut drawn = s.clone();
    let near = s.neighbours();
    for (i, node) in s.nodes.iter().enumerate().filter(|(_, n)| n.element == "N" && n.charge == 0) {
        let oxygen = near[i].iter().find(|(to, order)| *order == 2 && s.nodes[*to].element == "O");
        if let (Some((to, _)), 5) = (oxygen, near[i].iter().map(|b| b.1).sum::<u8>() + node.hydrogens) {
            (drawn.nodes[i].charge, drawn.nodes[*to].charge) = (1, -1);
            for bond in drawn.bonds.iter_mut().filter(|b| (b.0, b.1) == (i, *to) || (b.1, b.0) == (i, *to)) {
                bond.2 = 1;
            }
        }
    }
    drawn
}

/// A fragment is there if one drawing of the structure contains it as a whole. Where the double bonds of a ring stand is a matter of
/// the drawing, so each single bond of benzene may be a double one, but no drawing has six single bonds. Whether a nitro group is
/// written with charges is one as well.
fn find_fragment(s: &Structure, fragment: &FragmentSpec) -> bool {
    let rings = if fragment.bonds.iter().any(|b| b.2 == AROMATIC) {
        let drawn = with_charges(s);
        aromatic(&drawn, &drawn.neighbours())
    } else {
        Vec::new()
    };
    let Written { merged: s, apart, room } = &written(s);
    let near = s.neighbours();
    let pi: Vec<u8> = near.iter().map(|list| list.iter().map(|(_, order)| order - 1).sum()).collect();
    let hybrids: Vec<u8> = (0..s.nodes.len()).map(|i| s.hybrid(&near, i)).collect();
    // With charges an atom has fewer double bonds: the nitrogen of a nitro group is sp2 then, for the search it is sp.
    let spare = |i: usize| if room[i] > 0 { room[i] } else { u8::from(apart.iter().any(|(_, minus)| *minus == i)) };
    let fits = |f: usize, i: usize| {
        let want = &fragment.atoms[f];
        want.element.as_ref().is_none_or(|e| *e == s.nodes[i].element)
            && (want.hybrid.is_empty() || (0..=spare(i)).any(|more| want.hybrid.contains(&(hybrids[i] + more))))
            && (want.hydrogens.is_empty() || want.hydrogens.contains(&s.nodes[i].hydrogens))
            && (!s.assigned || want.is.is_none_or(|a| a == i))
    };
    let bonded = |i: usize, j: usize, order: u8| {
        let pair = (i.min(j), i.max(j));
        if order == AROMATIC {
            return rings.contains(&pair);
        }
        near[i].iter().any(|(to, o)| *to == j && (order == 0 || order == *o || order - 1 <= pi[i].min(pi[j])))
    };
    let whole = |placed: &[Option<usize>]| {
        let stated = fragment.bonds.iter().filter(|(_, _, order)| (1..AROMATIC).contains(order));
        let wanted: Vec<(usize, usize, u8)> =
            stated.filter_map(|(a, b, order)| Some((placed[*a]?, placed[*b]?, *order))).collect();
        // A single bond where the search has N=O is there with charges, once for each nitrogen.
        let (mut left, mut used) = (pi.clone(), vec![0; room.len()]);
        let mut others = true;
        for &(a, b, order) in &wanted {
            let pair = apart.iter().find(|pair| order == 1 && (**pair == (a, b) || **pair == (b, a)));
            if let Some(&(plus, minus)) = pair {
                used[plus] += 1;
                if used[plus] > room[plus] {
                    return false;
                }
                left[plus] -= 1;
                left[minus] -= 1;
            } else {
                others &= near[a].contains(&(b, order));
            }
        }
        others || can_be_drawn(&near, &left, &wanted)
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
    place(&visit, 0, &mut placed, s.nodes.len(), &fits, &whole, &|f, i, placed: &[Option<usize>]| {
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
    whole: &impl Fn(&[Option<usize>]) -> bool,
    joins: &impl Fn(usize, usize, &[Option<usize>]) -> bool,
) -> bool {
    let Some(&f) = visit.get(depth) else { return whole(placed) };
    for i in 0..n {
        if !placed.contains(&Some(i)) && fits(f, i) && joins(f, i, placed) {
            placed[f] = Some(i);
            if place(visit, depth + 1, placed, n, fits, whole, joins) {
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

    /// Nodes `C2` (two hydrogens), `O0` ... and bonds, as a structure.
    fn made(nodes: &str, bonds: &[(usize, usize, u8)]) -> Structure {
        let nodes = nodes.split(' ').map(|n| {
            let (element, h) = n.split_at(n.len() - 1);
            Node { element: element.into(), hydrogens: h.parse().unwrap(), charge: 0 }
        });
        Structure::new(nodes.collect(), bonds.iter().copied(), false)
    }

    #[test]
    fn aromatic_rings_whatever_the_places_of_the_double_bonds() {
        let count = |s: &Structure| aromatic(s, &s.neighbours()).len();
        // Naphthalene in its three forms: the ring bonds and the one in the middle.
        let ring = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (8, 9), (0, 9), (4, 9)];
        for doubles in [[0, 2, 5, 7, 10], [1, 3, 5, 7, 9], [0, 2, 4, 6, 8]] {
            let bonds: Vec<_> =
                ring.iter().enumerate().map(|(k, (a, b))| (*a, *b, 1 + u8::from(doubles.contains(&k)))).collect();
            assert_eq!(count(&made("C1 C1 C1 C1 C0 C1 C1 C1 C1 C0", &bonds)), 11, "{doubles:?}");
        }
        let five = |last: &str, extra: &[(usize, usize, u8)]| {
            let bonds = [&[(0, 1, 2), (1, 2, 1), (2, 3, 2), (3, 4, 1), (0, 4, 1)], extra].concat();
            count(&made(&format!("C1 C1 C1 C1 {last}"), &bonds))
        };
        assert_eq!((five("O0", &[]), five("N1", &[]), five("C2", &[])), (5, 5, 0)); // furan, pyrrole, cyclopentadiene
        assert_eq!(five("C0 O0", &[(4, 5, 2)]), 0); // cyclopentadienone
        // 2-Pyridone is, para-quinone is not.
        let pyridone = [(0, 1, 2), (1, 2, 1), (2, 3, 2), (3, 4, 1), (4, 5, 1), (0, 5, 1), (4, 6, 2)];
        assert_eq!(count(&made("C1 C1 C1 C1 C0 N1 O0", &pyridone)), 6);
        let quinone = [(0, 1, 2), (1, 2, 1), (2, 3, 1), (3, 4, 2), (4, 5, 1), (0, 5, 1), (2, 6, 2), (5, 7, 2)];
        assert_eq!(count(&made("C1 C1 C0 C1 C1 C0 O0 O0", &quinone)), 0);
        // Opposite carbons of a benzene ring under one CH2: such a ring cannot be flat.
        let bridged = [(0, 1, 2), (1, 2, 1), (2, 3, 2), (3, 4, 1), (4, 5, 2), (0, 5, 1), (0, 6, 1), (3, 6, 1)];
        assert_eq!(count(&made("C0 C1 C1 C0 C1 C1 C2", &bridged)), 0);
        // Styrene: the double bond outside belongs to no ring.
        let styrene = [(0, 1, 2), (1, 2, 1), (2, 3, 2), (3, 4, 1), (4, 5, 2), (0, 5, 1), (5, 6, 1), (6, 7, 2)];
        assert_eq!(count(&made("C1 C1 C1 C1 C1 C0 C1 C2", &styrene)), 6);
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
