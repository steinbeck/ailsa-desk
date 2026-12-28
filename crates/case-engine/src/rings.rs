//! Rings of a structure: a smallest set of rings from which all others can be put together, and the systems they form.

use crate::graph::Structure;
use std::collections::VecDeque;

/// Bonds of a ring as bits, by position in [`Structure::bonds`].
type Bonds = Vec<u64>;

/// Rings and ring systems of one structure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rings {
    /// Sizes of the rings of a minimum cycle basis, ascending: `[5, 6]` for indane, five times 4 for cubane. The sizes
    /// do not depend on the choice of the basis.
    pub sizes: Vec<u8>,
    /// Atoms of each system of rings that share bonds; rings joined in a single atom (spiro) are systems of their own.
    pub systems: Vec<Vec<usize>>,
}

/// Finds both by Horton's method (SIAM J. Comput. 1987, 16, 358): the shortest ring through every atom and bond, taken
/// in the order of size as long as they are independent.
pub fn rings(structure: &Structure) -> Rings {
    let n = structure.nodes.len();
    let m = structure.bonds.len();
    let mut near: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (k, &(a, b, _)) in structure.bonds.iter().enumerate() {
        if a < n && b < n {
            near[a].push((b, k));
            near[b].push((a, k));
        }
    }
    let inside = without_chains(&near);
    for list in &mut near {
        list.retain(|(to, _)| inside[*to]);
    }
    let mut candidates: Vec<(usize, Bonds)> = Vec::new();
    // Independent rings: bonds - atoms + connected parts, counted among what is left.
    let mut wanted = structure.bonds.iter().filter(|b| b.0 < n && b.1 < n && inside[b.0] && inside[b.1]).count();
    wanted = wanted.saturating_sub(inside.iter().filter(|i| **i).count());
    let mut counted = vec![false; n];
    // Every ring has an atom where it meets another one or a bridge, unless it is all there is of its part.
    let forks = (0..n).filter(|i| inside[*i] && near[*i].len() > 2);
    let others = (0..n).filter(|i| inside[*i] && near[*i].len() == 2);
    for start in forks.chain(others) {
        if near[start].len() == 2 && counted[start] {
            continue;
        }
        let tree = shortest_paths(&near, start);
        if !counted[start] {
            wanted += 1;
            (0..n).filter(|i| tree[*i].is_some()).for_each(|i| counted[i] = true);
        }
        for (k, &(x, y, _)) in structure.bonds.iter().enumerate() {
            let (Some(Some(to_x)), Some(Some(to_y))) = (tree.get(x), tree.get(y)) else { continue };
            // The two ways must meet in the start only, otherwise the ring is found from another atom.
            if to_x.last == Some(k) || to_y.last == Some(k) || (to_x.branch == to_y.branch) {
                continue;
            }
            let mut bonds = vec![0u64; m.div_ceil(64)];
            bonds[k / 64] |= 1 << (k % 64);
            for mut at in [x, y] {
                while let Some(Some(Way { last: Some(bond), before, .. })) = tree.get(at) {
                    bonds[bond / 64] |= 1 << (bond % 64);
                    at = *before;
                }
            }
            candidates.push((to_x.length + to_y.length + 1, bonds));
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    let mut reduced: Vec<(usize, Bonds)> = Vec::with_capacity(wanted);
    let mut chosen: Vec<(usize, Bonds)> = Vec::with_capacity(wanted);
    for (size, bonds) in candidates {
        if chosen.len() == wanted {
            break;
        }
        let mut rest = bonds.clone();
        for (pivot, row) in &reduced {
            if rest[pivot / 64] >> (pivot % 64) & 1 == 1 {
                rest.iter_mut().zip(row).for_each(|(r, w)| *r ^= w);
            }
        }
        if let Some(word) = rest.iter().position(|w| *w != 0) {
            reduced.push((word * 64 + rest[word].trailing_zeros() as usize, rest));
            chosen.push((size, bonds));
        }
    }
    // Rings of the basis that share bonds, directly or through others, make up a system.
    let mut systems: Vec<Bonds> = Vec::new();
    for (_, bonds) in &chosen {
        let mut joined = bonds.clone();
        systems.retain(|other| {
            let touches = other.iter().zip(bonds).any(|(a, b)| a & b != 0);
            if touches {
                joined.iter_mut().zip(other).for_each(|(j, o)| *j |= o);
            }
            !touches
        });
        systems.push(joined);
    }
    let atoms = |bonds: &Bonds| {
        let mut list: Vec<usize> = structure
            .bonds
            .iter()
            .enumerate()
            .filter(|(k, _)| bonds[k / 64] >> (k % 64) & 1 == 1)
            .flat_map(|(_, &(a, b, _))| [a, b])
            .collect();
        list.sort_unstable();
        list.dedup();
        list
    };
    let mut systems: Vec<Vec<usize>> = systems.iter().map(atoms).collect();
    systems.sort_unstable();
    Rings { sizes: chosen.iter().map(|(size, _)| u8::try_from(*size).unwrap_or(u8::MAX)).collect(), systems }
}

/// Atoms that remain when ends of chains are taken away again and again: rings and what lies between them.
fn without_chains(near: &[Vec<(usize, usize)>]) -> Vec<bool> {
    let mut degree: Vec<usize> = near.iter().map(Vec::len).collect();
    let mut inside = vec![true; near.len()];
    let mut open: Vec<usize> = (0..near.len()).filter(|i| degree[*i] < 2).collect();
    while let Some(i) = open.pop() {
        inside[i] = false;
        for &(to, _) in near[i].iter().filter(|(to, _)| inside[*to]) {
            degree[to] -= 1;
            if degree[to] == 1 {
                open.push(to);
            }
        }
    }
    inside
}

/// The shortest way from the start to an atom.
#[derive(Clone)]
struct Way {
    length: usize,
    before: usize,
    /// The last bond, `None` at the start.
    last: Option<usize>,
    /// The first atom after the start.
    branch: usize,
}

fn shortest_paths(near: &[Vec<(usize, usize)>], start: usize) -> Vec<Option<Way>> {
    let mut tree: Vec<Option<Way>> = vec![None; near.len()];
    // The start gets a branch no other atom has.
    tree[start] = Some(Way { length: 0, before: start, last: None, branch: usize::MAX });
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let Some(way) = tree[at].clone() else { continue };
        for &(to, bond) in &near[at] {
            if tree[to].is_none() {
                let branch = if at == start { to } else { way.branch };
                tree[to] = Some(Way { length: way.length + 1, before: at, last: Some(bond), branch });
                queue.push_back(to);
            }
        }
    }
    tree
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::graph::Node;
    use proptest::prelude::*;

    fn structure(n: usize, bonds: &[(usize, usize)]) -> Structure {
        let node = Node { element: "C".into(), hydrogens: 0, charge: 0 };
        Structure::new(vec![node; n], bonds.iter().map(|(a, b)| (*a, *b, 1)), false)
    }

    fn sizes(n: usize, bonds: &[(usize, usize)]) -> (Vec<u8>, Vec<usize>) {
        let found = rings(&structure(n, bonds));
        (found.sizes, found.systems.iter().map(Vec::len).collect())
    }

    #[test]
    fn known_skeletons() {
        assert_eq!(sizes(4, &[(0, 1), (1, 2), (2, 3)]), (vec![], vec![]));
        let cube = [(0, 1), (1, 2), (2, 3), (0, 3), (4, 5), (5, 6), (6, 7), (4, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
        assert_eq!(sizes(8, &cube), (vec![4; 5], vec![8]));
        let norbornane = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (0, 5), (0, 6), (3, 6)];
        assert_eq!(sizes(7, &norbornane), (vec![5, 5], vec![7]));
        // Adamantane: four CH (0-3), six CH2 between them.
        let adamantane =
            [(0, 4), (1, 4), (0, 5), (2, 5), (0, 6), (3, 6), (1, 7), (2, 7), (1, 8), (3, 8), (2, 9), (3, 9)];
        assert_eq!(sizes(10, &adamantane), (vec![6, 6, 6], vec![10]));
        // Spiro[2.3]hexane and a cyclopropane apart from it.
        let spiro = [(0, 1), (1, 2), (0, 2), (0, 3), (3, 4), (4, 5), (0, 5), (6, 7), (7, 8), (6, 8), (5, 6)];
        assert_eq!(sizes(9, &spiro), (vec![3, 3, 4], vec![3, 4, 3]));
    }

    /// All rings by trying every path, then the smallest independent ones.
    fn by_force(s: &Structure) -> Vec<u8> {
        fn extend(s: &Structure, path: &mut Vec<usize>, bonds: u64, found: &mut Vec<(u32, u64)>) {
            for (k, &(a, b, _)) in s.bonds.iter().enumerate() {
                let last = *path.last().unwrap();
                let to = if a == last {
                    b
                } else if b == last {
                    a
                } else {
                    continue;
                };
                if bonds >> k & 1 == 1 {
                    continue;
                }
                if to == path[0] {
                    let ring = bonds | 1 << k;
                    found.push((ring.count_ones(), ring));
                } else if to > path[0] && !path.contains(&to) {
                    path.push(to);
                    extend(s, path, bonds | 1 << k, found);
                    path.pop();
                }
            }
        }
        let mut found = Vec::new();
        (0..s.nodes.len()).for_each(|i| extend(s, &mut vec![i], 0, &mut found));
        found.sort_unstable();
        let mut rows: Vec<u64> = Vec::new();
        let mut sizes = Vec::new();
        for (size, ring) in found {
            let rest = rows.iter().fold(ring, |r, w| if r >> w.trailing_zeros() & 1 == 1 { r ^ w } else { r });
            if rest != 0 {
                rows.push(rest);
                sizes.push(u8::try_from(size).unwrap());
            }
        }
        sizes
    }

    proptest! {
        #[test]
        fn agrees_with_trying_everything(n in 3usize..9, seeds in prop::collection::vec((any::<u8>(), any::<u8>()), 2..13)) {
            let bonds: Vec<(usize, usize)> = seeds
                .iter()
                .map(|(a, b)| (usize::from(*a) % n, usize::from(*b) % n))
                .filter(|(a, b)| a != b)
                .map(|(a, b)| (a.min(b), a.max(b)))
                .collect();
            let s = structure(n, &bonds);
            prop_assert_eq!(rings(&s).sizes, by_force(&s));
        }
    }
}
