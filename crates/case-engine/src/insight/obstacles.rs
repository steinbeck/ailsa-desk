//! Reasons why a problem cannot have a solution that show without any search.

use crate::problem::{AtomSet, Count, LinkKind, Problem, Statement};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Each one alone excludes every solution. Atoms are positions in [`Problem::atoms`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Obstacle {
    /// A statement names an atom the problem does not have.
    UnknownAtom { statement: Statement },
    /// No allowed number of hydrogens goes with an allowed hybridisation and the valence.
    Valence { atom: usize },
    /// The atoms can carry `least` to `most` hydrogens, the formula has `needed`.
    HydrogenBalance { least: u32, most: u32, needed: u32 },
    /// Every double bond takes two sp2 atoms, but their number is decided and odd.
    OddSp2 { atoms: Vec<usize> },
    /// The valences left for bonds between the atoms add up to an odd number.
    OddValences { places: u32 },
    /// The atoms have `places` ends of bonds for each other at most; to hang together they need `needed`.
    NotConnected { places: u32, needed: u32 },
    /// Bonds or rules ask for more neighbours than the atom has room for.
    TooManyNeighbours { atom: usize, room: u8, statements: Vec<Statement> },
    /// None of the atoms that should carry the proton of a used link can have one.
    NoProton { link: String, atoms: Vec<usize> },
    /// The protons of `atom` have more partners within the usual reach than there can be: a methyl group sees four
    /// carbons at most in HMBC, one neighbour in COSY. At least `partners - most` of the links must mean something else.
    TooManyPartners { atom: usize, kind: LinkKind, most: u32, partners: Vec<usize>, links: Vec<String> },
    /// Nothing of the above, but no combination of the open alternatives agrees with formula, valences and links.
    NoCombination,
}

/// One way to be an atom: hydrogens, hybridisation and the neighbours that leaves room for.
struct Way {
    hydrogens: u8,
    hybrid: u8,
    room: u8,
}

/// Lists what can be found by counting. An empty list does not mean that there is a solution.
pub fn obstacles(problem: &Problem) -> Vec<Obstacle> {
    let unknown = unknown_atoms(problem);
    if !unknown.is_empty() || problem.atoms.is_empty() {
        return unknown;
    }
    let mut list = Vec::new();
    let ways: Vec<Vec<Way>> = (0..problem.atoms.len()).map(|i| ways(problem, i)).collect();
    list.extend((0..ways.len()).filter(|i| ways[*i].is_empty()).map(|atom| Obstacle::Valence { atom }));
    if list.is_empty() {
        balance(problem, &ways, &mut list);
    }
    // `None` for atoms that are impossible anyway.
    let most_room: Vec<Option<u8>> = ways.iter().map(|w| w.iter().map(|w| w.room).max()).collect();
    neighbours(problem, &most_room, &mut list);
    let can_carry = |i: &usize| ways[*i].iter().any(|w| w.hydrogens > 0);
    for link in problem.links.iter().filter(|l| l.used) {
        let sides: &[&Vec<usize>] = if link.kind == LinkKind::Cosy { &[&link.a, &link.b] } else { &[&link.b] };
        for side in sides.iter().filter(|side| !side.iter().any(can_carry)) {
            list.push(Obstacle::NoProton { link: link.id.clone(), atoms: (*side).clone() });
        }
    }
    partners(problem, &most_room, &mut list);
    if list.is_empty() {
        let combinations = problem.combinations(1);
        if combinations.list.is_empty() && !combinations.more {
            list.push(Obstacle::NoCombination);
        }
    }
    list
}

fn unknown_atoms(problem: &Problem) -> Vec<Obstacle> {
    let known = |list: &[usize]| list.iter().all(|i| *i < problem.atoms.len());
    let links = problem.links.iter().filter(|l| l.used && !(known(&l.a) && known(&l.b)));
    let links = links.map(|l| Statement::Link { id: l.id.clone() });
    let bonds = problem.bonds.iter().filter(|b| !known(&[b.a, b.b])).map(|b| Statement::Bond { id: b.id.clone() });
    let rules = problem.rules.iter().filter(|r| {
        let of = if let AtomSet::Atoms(of) = &r.of { known(of) } else { true };
        !known(&r.atoms) || !of
    });
    let rules = rules.map(|r| Statement::Rule { id: r.id.clone() });
    links.chain(bonds).chain(rules).map(|statement| Obstacle::UnknownAtom { statement }).collect()
}

fn ways(problem: &Problem, atom: usize) -> Vec<Way> {
    let alone = problem.atoms.len() == 1;
    let (readings, _) = problem.readings();
    let mut ways: Vec<Way> = Vec::new();
    for settled in readings.iter().map(|r| problem.with_valences(&r.valences)) {
        let spec = &settled.atoms[atom];
        for (hydrogens, hybrid) in spec.hydrogens.iter().flat_map(|h| spec.hybrid.iter().map(move |y| (*h, *y))) {
            let Some(room) = settled.room(atom, hydrogens, hybrid).filter(|n| *n > 0 || alone) else { continue };
            if !ways.iter().any(|w| (w.hydrogens, w.hybrid, w.room) == (hydrogens, hybrid, room)) {
                ways.push(Way { hydrogens, hybrid, room });
            }
        }
    }
    ways
}

/// Sums of the smallest and largest value over all atoms.
fn range(ways: &[Vec<Way>], value: fn(&Way) -> u8) -> (u32, u32) {
    ways.iter().fold((0, 0), |(least, most), w| {
        let values = w.iter().map(|w| u32::from(value(w)));
        (least + values.clone().min().unwrap_or(0), most + values.max().unwrap_or(0))
    })
}

fn balance(problem: &Problem, ways: &[Vec<Way>], list: &mut Vec<Obstacle>) {
    let (least, most) = range(ways, |w| w.hydrogens);
    if let Some(needed) = problem.hydrogens.filter(|h| !(least..=most).contains(h)) {
        list.push(Obstacle::HydrogenBalance { least, most, needed });
    }
    let sp2: Vec<usize> = (0..ways.len()).filter(|i| ways[*i].iter().any(|w| w.hybrid == 2)).collect();
    let odd_sp2 = sp2.len() % 2 == 1 && sp2.iter().all(|i| ways[*i].iter().all(|w| w.hybrid == 2));
    if odd_sp2 {
        list.push(Obstacle::OddSp2 { atoms: sp2 });
    }
    let (fewest, places) = range(ways, |w| w.room);
    if places == fewest && !places.is_multiple_of(2) && !odd_sp2 {
        list.push(Obstacle::OddValences { places });
    }
    let needed = 2 * u32::try_from(ways.len().saturating_sub(1)).unwrap_or(0);
    if places < needed {
        list.push(Obstacle::NotConnected { places, needed });
    }
}

fn neighbours(problem: &Problem, most_room: &[Option<u8>], list: &mut Vec<Obstacle>) {
    for (atom, room) in most_room.iter().enumerate() {
        let Some(room) = *room else { continue };
        let mut wanted: BTreeMap<usize, Statement> = BTreeMap::new();
        for bond in problem.bonds.iter().filter(|b| b.a == atom || b.b == atom) {
            let other = if bond.a == atom { bond.b } else { bond.a };
            wanted.entry(other).or_insert(Statement::Bond { id: bond.id.clone() });
        }
        if wanted.len() > usize::from(room) {
            list.push(Obstacle::TooManyNeighbours { atom, room, statements: wanted.into_values().collect() });
        }
        for rule in problem.rules.iter().filter(|r| r.atoms.contains(&atom) && r.count != Count::AtMost && r.n > room) {
            let statements = vec![Statement::Rule { id: rule.id.clone() }];
            list.push(Obstacle::TooManyNeighbours { atom, room, statements });
        }
    }
}

fn partners(problem: &Problem, most_room: &[Option<u8>], list: &mut Vec<Obstacle>) {
    for (atom, room) in most_room.iter().enumerate() {
        let Some(room) = *room else { continue };
        // A neighbour brings itself and what else is bound to it.
        let largest =
            most_room.iter().enumerate().filter(|(i, _)| *i != atom).filter_map(|(_, r)| *r).max().unwrap_or(0);
        for (kind, most) in [(LinkKind::Hmbc, u32::from(room) * u32::from(largest)), (LinkKind::Cosy, u32::from(room))]
        {
            let mut partners = BTreeSet::new();
            let mut links = Vec::new();
            for link in problem.links.iter().filter(|l| l.used && l.kind == kind) {
                // Only what is certain counts: both ends known, no exceptional reach.
                let ([a], [b]) = (&link.a[..], &link.b[..]) else { continue };
                let other = match (*a == atom, *b == atom) {
                    (false, true) => *a,
                    (true, false) if kind == LinkKind::Cosy => *b,
                    _ => continue,
                };
                if link.effective_reach().1 <= kind.usual_reach().1 {
                    partners.insert(other);
                    links.push(link.id.clone());
                }
            }
            // Links the general tolerance may stretch do not have to be partners within the usual reach.
            if u32::try_from(partners.len()).unwrap_or(u32::MAX) > most + u32::from(problem.long_range) {
                let partners = partners.into_iter().collect();
                list.push(Obstacle::TooManyPartners { atom, kind, most, partners, links });
            }
        }
    }
}
