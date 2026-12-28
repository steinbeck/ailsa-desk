//! Which atom of a drawn structure is which atom of the problem? A search of its own, without an engine.
//!
//! A drawn structure has no names. The assignment that violates the fewest statements says whether the structure is a
//! solution (none violated) and, if not, what stands against it.

use crate::check::violated;
use crate::formula::valence;
use crate::graph::{Distances, FAR, Structure};
use crate::problem::{AtomSet, LinkKind, LinkSpec, Problem, Statement};
use std::collections::BTreeSet;
use std::time::Instant;

/// What the search found.
#[derive(Debug, Clone, Default)]
pub(crate) struct Assigned {
    /// Assignments with the fewest violations, one for each different set of violated statements at least.
    pub best: Vec<Scored>,
    /// No assignment violates fewer than this many.
    pub at_least: usize,
    /// All sets of this size were found. Otherwise the clock ended the search.
    pub complete: bool,
}

/// An assignment and what it costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scored {
    pub structure: Structure,
    /// Violated statements, among them decided hydrogen counts and hybridisations.
    pub against: Vec<Statement>,
    /// Links longer than usual that the general tolerance may cover, if there are not too many.
    pub long: Vec<String>,
}

impl Scored {
    fn of(problem: &Problem, structure: Structure) -> Self {
        let near = structure.neighbours();
        let distances = structure.distances();
        let strict = violated(problem, &structure);
        let is_long = |link: &&LinkSpec| {
            let pairs = link.a.iter().flat_map(|a| link.b.iter().map(|b| (*a, *b)));
            let bonds = |a, b| apart(&structure, &distances, link.kind, a, b);
            Reach::of(problem, link, pairs, &bonds) == Reach::Long
        };
        let long: Vec<String> = problem.links.iter().filter(|l| l.used).filter(is_long).map(|l| l.id.clone()).collect();
        let mut against: Vec<Statement> = Vec::new();
        for (atom, (spec, node)) in problem.atoms.iter().zip(&structure.nodes).enumerate() {
            if !spec.hydrogens.contains(&node.hydrogens) {
                against.push(Statement::Hydrogens { atom });
            }
            if !spec.hybrid.contains(&structure.hybrid(&near, atom)) {
                against.push(Statement::Hybridisation { atom });
            }
        }
        against.extend(strict.into_iter().filter(|s| !matches!(s, Statement::Link { id } if long.contains(id))));
        Self { structure, against, long }
    }

    pub fn cost(&self, problem: &Problem) -> usize {
        self.against.len() + self.long.len().saturating_sub(usize::from(problem.long_range))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Within,
    Long,
    No,
}

impl Reach {
    /// The best any of the pairs does.
    fn of(
        problem: &Problem,
        link: &LinkSpec,
        pairs: impl Iterator<Item = (usize, usize)>,
        bonds: &dyn Fn(usize, usize) -> Option<u8>,
    ) -> Self {
        let (least, most) = link.effective_reach();
        let longest = if link.reach.is_none() && problem.long_range > 0 { problem.long_range_reach } else { most };
        let each = pairs.map(|(a, b)| match bonds(a, b) {
            Some(d) if (least..=most).contains(&d) => Self::Within,
            Some(d) if (least..=longest).contains(&d) => Self::Long,
            _ => Self::No,
        });
        each.min().unwrap_or(Self::No)
    }
}

/// Bonds between the coupled nuclei of two nodes, if both have what the link needs.
fn apart(s: &Structure, distances: &Distances, kind: LinkKind, a: usize, b: usize) -> Option<u8> {
    let proton = |i: usize| s.nodes[i].hydrogens > 0;
    let d = distances.between(a, b);
    let suits = (a != b || kind == LinkKind::OneBond) && proton(b) && (kind != LinkKind::Cosy || proton(a));
    (suits && d != FAR).then(|| d.saturating_add(kind.outside()))
}

/// Element, charge and valence: atoms that differ in one of these are never the same atom.
pub(crate) fn kinds_of_problem(problem: &Problem) -> Vec<(String, i8, u8)> {
    let usual = |e: &str| valence(e).and_then(|v| u8::try_from(v).ok()).unwrap_or(0);
    problem
        .atoms
        .iter()
        .map(|a| (a.element.clone(), a.charge, a.valence.unwrap_or_else(|| usual(&a.element))))
        .collect()
}

/// The same for a structure. The valence of a charged atom is told as the one of the neutral element.
pub(crate) fn kinds_of_structure(s: &Structure) -> Vec<(String, i8, u8)> {
    let near = s.neighbours();
    s.nodes
        .iter()
        .zip(&near)
        .map(|(node, near)| {
            let bonds: u8 = node.hydrogens.saturating_add(near.iter().map(|b| b.1).sum());
            let shift = match node.element.as_str() {
                "N" | "P" | "O" | "S" | "F" | "Cl" | "Br" | "I" => node.charge,
                "B" => -node.charge,
                _ => -node.charge.abs(),
            };
            (node.element.clone(), node.charge, u8::try_from(i16::from(bonds) - i16::from(shift)).unwrap_or(0))
        })
        .collect()
}

/// The structure with charges as the problem writes them: a nitro group with N(V) if the problem has no charged atoms, as
/// N+ and O- if it has.
pub(crate) fn written_like(problem: &Problem, s: &Structure) -> Structure {
    let mut s = s.clone();
    if problem.atoms.iter().all(|a| a.charge == 0) {
        for k in 0..s.bonds.len() {
            let (a, b, order) = s.bonds[k];
            let (x, y) = (s.nodes[a].charge, s.nodes[b].charge);
            if order < 3 && x != 0 && x == -y && x.abs() == 1 {
                s.bonds[k].2 += 1;
                s.nodes[a].charge = 0;
                s.nodes[b].charge = 0;
            }
        }
    } else {
        let kinds = kinds_of_structure(&s);
        for (n, _) in kinds.iter().enumerate().filter(|(_, k)| k.0 == "N" && k.1 == 0 && k.2 == 5) {
            let oxide = s.bonds.iter().position(|b| {
                let other = if b.0 == n { b.1 } else { b.0 };
                (b.0 == n || b.1 == n) && b.2 == 2 && s.nodes[other].element == "O"
            });
            if let Some(k) = oxide {
                let (a, b, _) = s.bonds[k];
                s.bonds[k].2 = 1;
                s.nodes[n].charge = 1;
                s.nodes[if a == n { b } else { a }].charge = -1;
            }
        }
    }
    s
}

/// Finds the assignments with the fewest violated statements. The kinds of atoms must be the same (see
/// [`kinds_of_problem`]); `most` is the largest number of assignments returned.
///
/// A quick search by exchanging atoms gives an upper limit. Then all assignments with 0, 1, 2 ... violations are tried, so
/// that the first number with a result is the smallest one.
pub(crate) fn assign(problem: &Problem, structure: &Structure, most: usize, deadline: Instant) -> Assigned {
    let Some(mut search) = Search::new(problem, structure, most, deadline) else { return Assigned::default() };
    let now = Instant::now();
    let rough = search.by_exchange(now + deadline.saturating_duration_since(now) / 5);
    let limit = rough.as_ref().map_or(usize::MAX, |r| r.cost(problem));
    for bound in search.constant..=limit {
        search.bound = bound;
        search.found.clear();
        search.descend(search.constant, 0);
        if !search.found.is_empty() {
            return Assigned { best: search.found, at_least: bound, complete: !search.stopped };
        }
        if search.stopped {
            return Assigned { best: rough.into_iter().collect(), at_least: bound, complete: false };
        }
    }
    Assigned::default()
}

struct Search<'a> {
    problem: &'a Problem,
    structure: &'a Structure,
    distances: Distances,
    near: Vec<Vec<(usize, u8)>>,
    /// Violated in every assignment: forbidden rings, fragments without named atoms.
    constant: usize,
    /// Per atom and node what is violated by this place alone and together with the atoms placed so far; `None` where
    /// the atom cannot be.
    cost: Vec<Vec<Option<u16>>>,
    /// Links with one atom on each side, by atom: the other atom and whether that is the one with the proton.
    simple: Vec<Vec<(usize, usize, bool)>>,
    /// Links between several atoms, rules and classes.
    others: Vec<Other<'a>>,
    /// For each of them what is certain with the atoms placed so far; it can only get worse with more of them.
    certain: Vec<Reach>,
    /// Bonds demanded, by atom.
    bonds: Vec<Vec<usize>>,
    /// Same name for atoms nothing tells apart, and for nodes with the same neighbours.
    same_atom: Vec<usize>,
    same_node: Vec<usize>,
    /// The class of each atom as a position in `others`.
    class: Vec<Option<usize>>,
    /// Same name for equivalent nodes; empty if the problem does not ask for it.
    orbits: Vec<usize>,
    node_of: Vec<Option<usize>>,
    taken: Vec<bool>,
    bound: usize,
    most: usize,
    found: Vec<Scored>,
    sets: BTreeSet<(Vec<Statement>, Vec<String>)>,
    deadline: Instant,
    steps: u32,
    stopped: bool,
}

struct Other<'a> {
    atoms: Vec<usize>,
    what: What<'a>,
}

enum What<'a> {
    Link(&'a LinkSpec),
    Rule(&'a crate::problem::RuleSpec),
    Equivalent,
}

impl<'a> Search<'a> {
    fn new(problem: &'a Problem, structure: &'a Structure, most: usize, deadline: Instant) -> Option<Self> {
        let n = problem.atoms.len();
        if structure.nodes.len() != n || n == 0 {
            return None;
        }
        let near = structure.neighbours();
        let (of_problem, of_structure) = (kinds_of_problem(problem), kinds_of_structure(structure));
        let cost = problem
            .atoms
            .iter()
            .zip(&of_problem)
            .map(|(atom, kind)| {
                let at = |node: usize| {
                    let wrong = u16::from(!atom.hydrogens.contains(&structure.nodes[node].hydrogens))
                        + u16::from(!atom.hybrid.contains(&structure.hybrid(&near, node)));
                    (of_structure[node] == *kind).then_some(wrong)
                };
                (0..n).map(at).collect()
            })
            .collect();
        let valid = |list: &[usize]| list.iter().all(|i| *i < n);
        let mut simple: Vec<Vec<(usize, usize, bool)>> = vec![Vec::new(); n];
        let mut others = Vec::new();
        for (k, link) in problem.links.iter().enumerate().filter(|(_, l)| l.used && l.kind != LinkKind::OneBond) {
            if !valid(&link.a) || !valid(&link.b) {
                return None;
            }
            if let ([a], [b]) = (&link.a[..], &link.b[..])
                && a != b
            {
                simple[*a].push((k, *b, true));
                simple[*b].push((k, *a, false));
            } else {
                let atoms = link.a.iter().chain(&link.b).copied().collect();
                others.push(Other { atoms, what: What::Link(link) });
            }
        }
        for rule in &problem.rules {
            let mut atoms = rule.atoms.clone();
            if let AtomSet::Atoms(of) = &rule.of {
                atoms.extend(of);
            }
            if !valid(&atoms) {
                return None;
            }
            others.push(Other { atoms, what: What::Rule(rule) });
        }
        let mut class = vec![None; n];
        for (_, atoms) in problem.classes() {
            atoms.iter().for_each(|i| class[*i] = Some(others.len()));
            others.push(Other { atoms, what: What::Equivalent });
        }
        let orbit = |i: usize| (0..i).find(|j| structure.equivalent(&[*j, i])).unwrap_or(i);
        let orbits = if problem.classes().is_empty() { Vec::new() } else { (0..n).map(orbit).collect() };
        let mut bonds = vec![Vec::new(); n];
        for bond in &problem.bonds {
            if !valid(&[bond.a, bond.b]) {
                return None;
            }
            bonds[bond.a].push(bond.b);
            bonds[bond.b].push(bond.a);
        }
        let named = |f: &crate::problem::FragmentSpec| f.atoms.iter().any(|a| a.is.is_some());
        let loose = Structure { assigned: false, ..structure.clone() };
        let rings = problem.forbidden_rings.iter().filter(|size| structure.has_ring_of(**size)).count();
        let fragments = problem.fragments.iter().filter(|f| !named(f) && loose.contains(f) != f.required).count();
        let mut around: Vec<Vec<(usize, u8)>> = near.clone();
        around.iter_mut().for_each(|list| list.sort_unstable());
        let twin = |i: usize| {
            (0..i).find(|&j| structure.nodes[i] == structure.nodes[j] && around[i] == around[j]).unwrap_or(i)
        };
        Some(Self {
            problem,
            structure,
            distances: structure.distances(),
            near,
            constant: rings + fragments,
            cost,
            simple,
            certain: vec![Reach::Within; others.len()],
            others,
            bonds,
            same_atom: indistinct(problem),
            same_node: (0..n).map(twin).collect(),
            orbits,
            class,
            node_of: vec![None; n],
            taken: vec![false; n],
            bound: 0,
            most,
            found: Vec::new(),
            sets: BTreeSet::new(),
            deadline,
            steps: 0,
            stopped: false,
        })
    }

    fn reach(&self, link: &LinkSpec, a: usize, b: usize) -> Reach {
        Reach::of(self.problem, link, std::iter::once((a, b)), &|a, b| {
            apart(self.structure, &self.distances, link.kind, a, b)
        })
    }

    /// Places the remaining atoms so that no more than `bound` is violated. `cost` counts what is certain so far, `long`
    /// the links that use the general tolerance.
    fn descend(&mut self, cost: usize, long: usize) {
        self.steps += 1;
        if self.steps.is_multiple_of(256) && Instant::now() >= self.deadline {
            self.stopped = true;
        }
        if self.stopped || self.found.len() >= self.most {
            self.stopped = true;
            return;
        }
        let excess = long.saturating_sub(usize::from(self.problem.long_range));
        // The cheapest place of every open atom; what a link costs is noted at one of its atoms only.
        let mut rest = 0;
        let mut open: Vec<(usize, usize)> = Vec::new();
        for (atom, row) in self.cost.iter().enumerate().filter(|(i, _)| self.node_of[*i].is_none()) {
            let free = row.iter().zip(&self.taken).filter(|(_, t)| !**t).filter_map(|(c, _)| *c);
            let Some(least) = free.min() else { return };
            rest += usize::from(least);
            open.push((atom, usize::from(least)));
        }
        if cost + excess + rest > self.bound {
            return;
        }
        let spare = self.bound - cost - excess - rest;
        // The atom with the fewest possible places comes next.
        let nodes = self.taken.len();
        let places = |atom, least| (0..nodes).filter(|node| self.suits(atom, *node, least + spare)).count();
        let Some(&(atom, least)) =
            open.iter().min_by_key(|(a, least)| (places(*a, *least), std::cmp::Reverse(self.simple[*a].len())))
        else {
            self.keep();
            return;
        };
        for node in 0..nodes {
            let Some(here) = self.cost[atom][node].filter(|_| self.suits(atom, node, least + spare)) else { continue };
            let before = self.certain.clone();
            let long_pairs = self.place(atom, node);
            let count = |list: &[Reach], what: Reach| list.iter().filter(|r| **r == what).count();
            let worse = count(&self.certain, Reach::No) - count(&before, Reach::No);
            let longer = long + long_pairs + count(&self.certain, Reach::Long) - count(&before, Reach::Long);
            self.descend(cost + usize::from(here) + worse, longer);
            self.unplace(atom, node);
            self.certain = before;
        }
    }

    /// Can the atom go to this node for no more than `most`?
    fn suits(&self, atom: usize, node: usize, most: usize) -> bool {
        let Some(cost) = self.cost[atom][node].filter(|_| !self.taken[node]) else { return false };
        // Another member of its class is in a place of a different kind.
        let apart = self.class[atom].is_some_and(|k| {
            let differs = |i: &usize| self.node_of[*i].is_some_and(|n| self.orbits[n] != self.orbits[node]);
            self.certain[k] == Reach::Within && self.others[k].atoms.iter().any(differs)
        });
        if usize::from(cost) + usize::from(apart) > most {
            return false;
        }
        // Of nodes with the same neighbours the first free one stands for all; atoms nothing tells apart take their nodes
        // in ascending order. In every group of equivalent assignments the first one satisfies both.
        let twin = (0..node).any(|j| self.same_node[j] == self.same_node[node] && !self.taken[j]);
        let order = |i: usize| self.same_atom[i] == self.same_atom[atom] && self.node_of[i].is_some_and(|m| m > node);
        !twin && !(0..self.node_of.len()).any(order)
    }

    /// Notes for all open atoms what the new place means for them. Returns the number of links between two atoms that
    /// turned out long.
    fn place(&mut self, atom: usize, node: usize) -> usize {
        self.node_of[atom] = Some(node);
        self.taken[node] = true;
        let mut long = 0;
        for k in 0..self.simple[atom].len() {
            let (link, other, first) = self.simple[atom][k];
            let link = &self.problem.links[link];
            if let Some(there) = self.node_of[other] {
                let (a, b) = if first { (node, there) } else { (there, node) };
                long += usize::from(self.reach(link, a, b) == Reach::Long);
            }
        }
        self.charge(atom, node, true);
        self.certain = self.others.iter().zip(&self.certain).map(|(o, known)| self.judge(o).max(*known)).collect();
        long
    }

    fn unplace(&mut self, atom: usize, node: usize) {
        self.charge(atom, node, false);
        self.node_of[atom] = None;
        self.taken[node] = false;
    }

    /// Adds or removes the cost of links and bonds from a placed atom to the open ones.
    fn charge(&mut self, atom: usize, node: usize, add: bool) {
        let change = |cost: &mut Option<u16>| {
            if let Some(c) = cost {
                *c = if add { *c + 1 } else { *c - 1 };
            }
        };
        for k in 0..self.simple[atom].len() {
            let (link, other, first) = self.simple[atom][k];
            if self.node_of[other].is_some() {
                continue;
            }
            let link = &self.problem.links[link];
            for there in 0..self.taken.len() {
                let (a, b) = if first { (node, there) } else { (there, node) };
                if self.reach(link, a, b) == Reach::No {
                    change(&mut self.cost[other][there]);
                }
            }
        }
        for k in 0..self.bonds[atom].len() {
            let other = self.bonds[atom][k];
            if self.node_of[other].is_none() {
                for there in 0..self.taken.len() {
                    if self.distances.between(node, there) != 1 {
                        change(&mut self.cost[other][there]);
                    }
                }
            }
        }
    }

    /// The best that is still possible for a statement about several atoms.
    fn judge(&self, other: &Other<'_>) -> Reach {
        let node = |i: usize| self.node_of[i];
        let certain = |broken: bool| if broken { Reach::No } else { Reach::Within };
        match other.what {
            What::Link(link) => {
                // An open atom may still go to any free node of its kind.
                let free =
                    |i: usize| (0..self.taken.len()).filter(move |n| !self.taken[*n] && self.cost[i][*n].is_some());
                let best = |(a, b): (usize, usize)| match (node(a), node(b)) {
                    _ if a == b => Reach::No,
                    (Some(x), Some(y)) => self.reach(link, x, y),
                    (Some(x), None) => free(b).map(|y| self.reach(link, x, y)).min().unwrap_or(Reach::No),
                    (None, Some(y)) => free(a).map(|x| self.reach(link, x, y)).min().unwrap_or(Reach::No),
                    (None, None) => Reach::Within,
                };
                let pairs = link.a.iter().flat_map(|a| link.b.iter().map(move |b| (*a, *b)));
                pairs.map(best).min().unwrap_or(Reach::No)
            }
            What::Rule(rule) => {
                let mut placed = rule.clone();
                placed.atoms = rule.atoms.iter().filter_map(|i| node(*i)).collect();
                if let AtomSet::Atoms(of) = &rule.of {
                    if of.iter().any(|i| node(*i).is_none()) {
                        return Reach::Within;
                    }
                    placed.of = AtomSet::Atoms(of.iter().filter_map(|i| node(*i)).collect());
                }
                certain(!crate::check::satisfies(self.structure, &self.near, &placed))
            }
            What::Equivalent => {
                let mut orbits = other.atoms.iter().filter_map(|i| node(*i)).map(|n| self.orbits[n]);
                let first = orbits.next();
                certain(orbits.any(|o| Some(o) != first))
            }
        }
    }

    /// All atoms are placed: looks at the result as a whole and keeps it if it says something new.
    fn keep(&mut self) {
        let nodes: Vec<usize> = self.node_of.iter().flatten().copied().collect();
        let scored = Scored::of(self.problem, renumbered(self.structure, &nodes));
        // Fragments with named atoms are counted only here.
        if scored.cost(self.problem) == self.bound {
            let new = self.sets.insert((scored.against.clone(), scored.long.clone()));
            // Without any violation every assignment is of interest.
            if new || self.bound == 0 {
                self.found.push(scored);
            }
        }
    }

    /// Exchanges two atoms as long as that helps, from several beginnings.
    fn by_exchange(&self, deadline: Instant) -> Option<Scored> {
        let n = self.node_of.len();
        let mut best: Option<Scored> = None;
        for round in 0..12 {
            // Atoms in turn take a free node of their kind, the best one for hydrogens and hybridisation.
            let mut nodes = vec![usize::MAX; n];
            let mut taken = vec![false; n];
            for i in 0..n {
                let atom = (i * 7 + round * 5) % n;
                let atom = if n.is_multiple_of(7) { (i + round) % n } else { atom };
                let free = (0..n).map(|k| (k + round * 3) % n).filter(|k| !taken[*k]);
                let node = free.filter_map(|k| self.cost[atom][k].map(|c| (c, k))).min_by_key(|c| c.0)?.1;
                nodes[atom] = node;
                taken[node] = true;
            }
            let mut now = Scored::of(self.problem, renumbered(self.structure, &nodes));
            loop {
                let before = now.cost(self.problem);
                for a in 0..n {
                    for b in a + 1..n {
                        if self.cost[a][nodes[b]].is_none() || self.cost[b][nodes[a]].is_none() {
                            continue;
                        }
                        nodes.swap(a, b);
                        let next = Scored::of(self.problem, renumbered(self.structure, &nodes));
                        if next.cost(self.problem) < now.cost(self.problem) {
                            now = next;
                        } else {
                            nodes.swap(a, b);
                        }
                    }
                    if Instant::now() >= deadline {
                        break;
                    }
                }
                if now.cost(self.problem) == before {
                    break;
                }
            }
            if best.as_ref().is_none_or(|b| now.cost(self.problem) < b.cost(self.problem)) {
                best = Some(now);
            }
            if best.as_ref().is_some_and(|b| b.cost(self.problem) == self.constant) || Instant::now() >= deadline {
                break;
            }
        }
        best
    }
}

/// For each atom the first one that may change places with it without any statement noticing: atoms nothing tells apart,
/// and equivalent atoms that are always mentioned together.
fn indistinct(problem: &Problem) -> Vec<usize> {
    let mut same = problem.interchangeable();
    for (_, atoms) in problem.classes() {
        let Some(first) = atoms.first() else { continue };
        let (one, all) = (|i: &usize| atoms.contains(i), |side: &[usize]| atoms.iter().all(|i| side.contains(i)));
        let split = |side: &[usize]| side.iter().any(one) && !all(side);
        let named = problem.links.iter().any(|l| l.used && (split(&l.a) || split(&l.b)))
            || problem.bonds.iter().any(|b| one(&b.a) || one(&b.b))
            || problem
                .rules
                .iter()
                .any(|r| r.atoms.iter().any(one) || matches!(&r.of, AtomSet::Atoms(of) if of.iter().any(one)))
            || problem.fragments.iter().any(|f| f.atoms.iter().any(|a| a.is.is_some_and(|i| one(&i))));
        let spec = |i: &usize| (&problem.atoms[*i].hydrogens, &problem.atoms[*i].hybrid);
        if !named && atoms.iter().all(|i| spec(i) == spec(first)) {
            atoms.iter().for_each(|i| same[*i] = *first);
        }
    }
    same
}

/// The structure with atom `i` of the problem where `nodes[i]` was.
fn renumbered(s: &Structure, nodes: &[usize]) -> Structure {
    let mut atom_at = vec![0; nodes.len()];
    for (atom, node) in nodes.iter().enumerate() {
        atom_at[*node] = atom;
    }
    let bonds = s.bonds.iter().map(|&(a, b, order)| (atom_at[a], atom_at[b], order));
    Structure::new(nodes.iter().map(|i| s.nodes[*i].clone()).collect(), bonds, true)
}
