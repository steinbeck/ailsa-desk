//! Sulfoxides, sulfones, nitro groups, phosphates: atoms whose number of bonds asks for double bonds to certain elements.
//!
//! In a ring with alternating double bonds they can be placed in two ways, and engines list one of them. S(=O)(=N) in a ring may
//! come as S(=O)(=C) then. It is the same compound, so before a structure is given up the double bonds are placed anew.

use crate::formula::group;
use crate::graph::Structure;
use std::borrow::Cow;

/// More attempts than this are not made. Rings that big and that conjugated do not occur among natural products.
const MOST_STEPS: u32 = 50_000;

/// An atom, the elements its double bonds lead to, and how many of them there are at least.
type Group = (usize, &'static [&'static str], u8);

/// The structure with its double bonds where the groups want them; `Err` with the element of an atom if there is no way.
/// Hydrogens, neighbours and the number of double bonds of each atom stay what they are.
pub fn with_groups(structure: &Structure) -> Result<Cow<'_, Structure>, String> {
    let near = structure.neighbours();
    let groups: Vec<Group> = structure
        .nodes
        .iter()
        .zip(&near)
        .enumerate()
        .filter(|(_, (node, _))| node.charge == 0)
        .filter_map(|(i, (node, near))| {
            let bonds = near.iter().map(|b| b.1).sum::<u8>().saturating_add(node.hydrogens);
            group(&node.element, bonds).map(|(partners, least)| (i, partners, least))
        })
        .collect();
    let element = |i: usize| structure.nodes.get(i).map_or("", |n| n.element.as_str());
    let lacks = |(i, partners, least): &&Group| {
        near[*i].iter().filter(|(to, order)| *order == 2 && partners.contains(&element(*to))).count()
            < usize::from(*least)
    };
    let Some(first) = groups.iter().find(lacks) else { return Ok(Cow::Borrowed(structure)) };
    let mut placing = Placing {
        structure,
        more: vec![0; structure.bonds.len()],
        fixed: vec![false; structure.bonds.len()],
        need: near.iter().map(|list| list.iter().map(|(_, order)| order.saturating_sub(1)).sum()).collect(),
        steps: 0,
    };
    if placing.groups(&groups) {
        let mut placed = structure.clone();
        for (bond, more) in placed.bonds.iter_mut().zip(&placing.more) {
            bond.2 = 1 + more;
        }
        return Ok(Cow::Owned(placed));
    }
    // Not to know is no reason to drop a structure.
    if placing.steps > MOST_STEPS { Ok(Cow::Borrowed(structure)) } else { Err(element(first.0).to_owned()) }
}

struct Placing<'a> {
    structure: &'a Structure,
    /// Bonds of each pair beyond the first.
    more: Vec<u8>,
    /// Double bonds of a group, which must not become triple bonds.
    fixed: Vec<bool>,
    /// Bonds beyond the first each atom still has to get.
    need: Vec<u8>,
    steps: u32,
}

impl Placing<'_> {
    /// Double bonds of the groups first, then all others.
    fn groups(&mut self, groups: &[Group]) -> bool {
        let Some(((atom, partners, least), rest)) = groups.split_first() else { return self.others() };
        let has = (0..self.more.len()).filter(|b| self.fixed[*b] && self.leads(*b, *atom, partners).is_some()).count();
        self.group(*atom, partners, usize::from(*least).saturating_sub(has), 0, rest)
    }

    /// Places so many double bonds of one group, using only bonds from a certain one on: their order does not matter.
    fn group(&mut self, atom: usize, partners: &[&str], missing: usize, from: usize, rest: &[Group]) -> bool {
        if missing == 0 {
            return self.groups(rest);
        }
        for bond in from..self.more.len() {
            let Some(to) = self.leads(bond, atom, partners).filter(|_| !self.fixed[bond]) else { continue };
            if self.raise(bond, atom, to) {
                self.fixed[bond] = true;
                if self.group(atom, partners, missing - 1, bond + 1, rest) {
                    return true;
                }
                self.fixed[bond] = false;
                self.lower(bond, atom, to);
            }
        }
        false
    }

    /// The other end of a bond of this atom, if it is one of these elements.
    fn leads(&self, bond: usize, atom: usize, partners: &[&str]) -> Option<usize> {
        let to = self.across(bond, atom)?;
        partners.contains(&self.structure.nodes.get(to)?.element.as_str()).then_some(to)
    }

    fn across(&self, bond: usize, atom: usize) -> Option<usize> {
        let (a, b, _) = *self.structure.bonds.get(bond)?;
        if a == atom { Some(b) } else { (b == atom).then_some(a) }
    }

    fn raise(&mut self, bond: usize, a: usize, b: usize) -> bool {
        self.steps += 1;
        let free = self.steps <= MOST_STEPS && self.need[a] > 0 && self.need[b] > 0;
        if free {
            self.need[a] -= 1;
            self.need[b] -= 1;
            self.more[bond] += 1;
        }
        free
    }

    fn lower(&mut self, bond: usize, a: usize, b: usize) {
        self.need[a] += 1;
        self.need[b] += 1;
        self.more[bond] -= 1;
    }

    /// Goes on with the atom that has the fewest choices; most have one only.
    fn others(&mut self) -> bool {
        let mut fewest: Option<(usize, Vec<(usize, usize)>)> = None;
        for atom in (0..self.need.len()).filter(|i| self.need[*i] > 0) {
            let mut ways: Vec<(usize, usize)> = (0..self.more.len())
                .filter(|b| !self.fixed[*b])
                .filter_map(|b| self.across(b, atom).filter(|to| self.need[*to] > 0).map(|to| (b, to)))
                .collect();
            // As it was, where that is possible.
            ways.sort_by_key(|(b, _)| std::cmp::Reverse(self.structure.bonds[*b].2));
            if fewest.as_ref().is_none_or(|(_, least)| ways.len() < least.len()) {
                fewest = Some((atom, ways));
            }
        }
        let Some((atom, ways)) = fewest else { return true };
        for (bond, to) in ways {
            if self.raise(bond, atom, to) {
                if self.others() {
                    return true;
                }
                self.lower(bond, atom, to);
            }
        }
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::graph::Node;

    /// `S`, `C3` for a methyl group; bonds counted from 1.
    fn made(atoms: &str, bonds: &[(usize, usize, u8)]) -> Structure {
        let node = |a: &str| {
            let element: String = a.chars().take_while(|c| !c.is_ascii_digit()).collect();
            Node { hydrogens: a[element.len()..].parse().unwrap_or(0), element, charge: 0 }
        };
        let bonds = bonds.iter().map(|b| (b.0 - 1, b.1 - 1, b.2));
        Structure::new(atoms.split(' ').map(node).collect(), bonds, true)
    }

    /// Bonds with more than one line, counted from 1.
    fn doubles(s: &Structure) -> Vec<(usize, usize, u8)> {
        s.bonds.iter().filter(|b| b.2 > 1).map(|b| (b.0 + 1, b.1 + 1, b.2)).collect()
    }

    #[test]
    fn what_is_right_stays_as_it_is() {
        let sulfone = made("C3 S C3 O O", &[(1, 2, 1), (2, 3, 1), (2, 4, 2), (2, 5, 2)]);
        assert!(matches!(with_groups(&sulfone), Ok(Cow::Borrowed(_))));
        let thioether = made("C3 S C3", &[(1, 2, 1), (2, 3, 1)]);
        assert!(matches!(with_groups(&thioether), Ok(Cow::Borrowed(_))));
    }

    #[test]
    fn double_bonds_move_around_a_ring_but_not_along_a_chain() {
        // S(=O)(=C) in the ring, N=C beside it.
        let ring = [(1, 2, 1), (2, 3, 2), (3, 4, 1), (4, 5, 2), (5, 6, 1), (1, 6, 2), (1, 7, 1), (1, 8, 2)];
        let ylide = made("S N C1 C1 C1 C1 C3 O", &ring);
        let moved = with_groups(&ylide).unwrap();
        assert_eq!(doubles(&moved), [(1, 2, 2), (1, 8, 2), (3, 4, 2), (5, 6, 2)]);
        assert_eq!(moved.identity(), ylide.identity());
        // CH2=S(CH3)-O-CH3 is no sulfoxide, however the double bond is placed: O has two neighbours.
        let chain = made("C2 S C3 O C3", &[(1, 2, 2), (2, 3, 1), (2, 4, 1), (4, 5, 1)]);
        assert_eq!(with_groups(&chain).unwrap_err(), "S");
    }

    #[test]
    fn several_groups_in_one_ring_are_settled_together() {
        // Around the ring S N S N C C, a methyl group and =O on each S. S1=C, N=S3, N=C as given: S3 has its nitrogen, S1 has not.
        let ring = [(1, 2, 1), (2, 3, 2), (3, 4, 1), (4, 5, 2), (5, 6, 1), (1, 6, 2)];
        let mut bonds = ring.to_vec();
        bonds.extend([(1, 7, 2), (1, 8, 1), (3, 9, 2), (3, 10, 1)]);
        let moved = made("S N S N C1 C1 O C3 O C3", &bonds);
        assert_eq!(doubles(&with_groups(&moved).unwrap()), [(1, 2, 2), (1, 7, 2), (3, 4, 2), (3, 9, 2), (5, 6, 2)]);
        // With one nitrogen between them, one of the two sulfurs is left without.
        let one = made("S N S C1 C1 C1 O C3 O C3", &bonds);
        assert_eq!(with_groups(&one).unwrap_err(), "S");
    }

    #[test]
    fn triple_bonds_stay_where_they_are() {
        // A nitrile oxide, N with five bonds.
        let oxide = made("C3 C N O", &[(1, 2, 1), (2, 3, 3), (3, 4, 2)]);
        assert!(matches!(with_groups(&oxide), Ok(Cow::Borrowed(_))));
        // The ring from above with an ethynyl group beside S.
        let bonds = [
            (1, 2, 1),
            (2, 3, 2),
            (3, 4, 1),
            (4, 5, 2),
            (5, 6, 1),
            (1, 6, 2),
            (1, 7, 1),
            (1, 8, 2),
            (6, 9, 1),
            (9, 10, 3),
        ];
        let ylide = made("S N C1 C1 C1 C C3 O C C1", &bonds);
        assert_eq!(doubles(&with_groups(&ylide).unwrap()), [(1, 2, 2), (1, 8, 2), (3, 4, 2), (5, 6, 2), (9, 10, 3)]);
    }
}
