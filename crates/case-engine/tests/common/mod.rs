//! What several tests share: the example solved by hand, the engines, and a third engine that tries everything.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

use case_engine::engine::{Abilities, End, Engine, Input, Part, Task, Unable};
use case_engine::graph::Structure;
use case_engine::problem::{Assignment, AtomSpec, BondSpec, LinkKind, LinkSpec, Problem};
use case_engine::search::Limits;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const LIMITS: Limits = Limits { time: Duration::from_secs(60), solutions: 20_000, combinations: 24, parallel: 4 };

/// The program a variable names. Without it a test says so and passes, except where engines are required.
pub fn program(variable: &str) -> Option<PathBuf> {
    let found = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_file());
    if found.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "{variable} does not name a program");
        eprintln!("skipped: {variable} is not set");
    }
    found
}

/// Random cases to try: `PROPTEST_CASES` for a longer run, otherwise so many.
pub fn cases(usual: u32) -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

pub fn atom(element: &str, label: &str, shift: Option<f64>, hydrogens: &[u8], hybrid: &[u8]) -> AtomSpec {
    AtomSpec {
        element: element.into(),
        label: label.into(),
        shift,
        hydrogens: hydrogens.to_vec(),
        hybrid: hybrid.to_vec(),
        charge: 0,
        valence: None,
        or_valences: Vec::new(),
        class: None,
    }
}

/// nmrXiv S3041, C14H18O2, CC-BY-4.0, doi:10.57992/nmrxiv.p232.s3041. Shift, hydrogens, hybridisation.
const SHIFTS: [(f64, u8, u8); 14] = [
    (199.95, 0, 2),
    (163.11, 0, 2),
    (142.80, 1, 2),
    (117.32, 0, 2),
    (107.20, 1, 2),
    (57.93, 0, 3),
    (47.54, 0, 3),
    (38.13, 1, 3),
    (30.73, 2, 3),
    (29.43, 2, 3),
    (28.54, 2, 3),
    (19.70, 3, 3),
    (17.83, 3, 3),
    (14.57, 3, 3),
];

/// HMBC correlations of the methyl groups, of the furan protons, of the CH2 groups. Numbers from 1: carbon, proton.
const METHYL: [(usize, usize); 11] =
    [(1, 12), (6, 12), (7, 12), (9, 12), (6, 13), (7, 13), (8, 13), (10, 13), (7, 14), (8, 14), (11, 14)];
const FURAN: [(usize, usize); 6] = [(2, 3), (4, 3), (5, 3), (2, 5), (4, 5), (3, 5)];
const METHYLENE: [(usize, usize); 14] = [
    (1, 9),
    (6, 9),
    (2, 10),
    (4, 10),
    (6, 10),
    (7, 10),
    (8, 10),
    (6, 11),
    (8, 11),
    (9, 11),
    (14, 11),
    (11, 9),
    (8, 9),
    (12, 9),
];

pub fn link(kind: LinkKind, a: usize, b: usize) -> LinkSpec {
    let name = if kind == LinkKind::Cosy { "cosy" } else { "hmbc" };
    LinkSpec { id: format!("{name}-{a}-{b}"), kind, a: vec![a - 1], b: vec![b - 1], used: true, reach: None }
}

pub fn hmbc(pairs: &[(usize, usize)]) -> Vec<LinkSpec> {
    pairs.iter().map(|(a, b)| link(LinkKind::Hmbc, *a, *b)).collect()
}

/// The same, noted but not used.
pub fn held(pairs: &[(usize, usize)]) -> Vec<LinkSpec> {
    hmbc(pairs).into_iter().map(|l| LinkSpec { used: false, ..l }).collect()
}

pub fn bond(a: usize, b: usize) -> BondSpec {
    BondSpec { id: format!("bond-{a}-{b}"), a: a - 1, b: b - 1 }
}

/// The rounds of the evaluation by hand, each with everything the one before had.
pub fn round(number: u8) -> Problem {
    let mut atoms: Vec<AtomSpec> = SHIFTS
        .iter()
        .enumerate()
        .map(|(i, (shift, h, y))| atom("C", &format!("C{}", i + 1), Some(*shift), &[*h], &[*y]))
        .collect();
    atoms.push(atom("O", "O1", None, &[0], &[2]));
    atoms.push(atom("O", "O2", None, &[0], &[3]));
    let mut links: Vec<LinkSpec> =
        [(3, 5), (9, 11), (11, 8), (8, 14)].iter().map(|(a, b)| link(LinkKind::Cosy, *a, *b)).collect();
    links.extend(hmbc(&METHYL));
    let mut p = Problem { atoms, hydrogens: Some(18), links, bredt: true, long_range_reach: 4, ..Problem::default() };
    if number >= 2 {
        // 199.95 ppm is the C=O.
        p.bonds.push(bond(1, 15));
    }
    if number >= 3 {
        p.links.extend(hmbc(&FURAN));
        p.links.extend(hmbc(&METHYLENE));
    }
    if number >= 4 {
        // 142.80 ppm carries oxygen: 1J(CH) = 205 Hz.
        p.bonds.push(bond(3, 16));
    }
    if number >= 6 {
        p.bonds.push(bond(2, 16));
    }
    p
}

pub fn with(mut problem: Problem, links: Vec<LinkSpec>) -> Problem {
    problem.links.extend(links);
    problem
}

/// The two structures left in round 6 differ in the place of the C=O at the furan ring: C-3 (right) or C-2.
pub fn is_right(structure: &Structure) -> bool {
    structure.bonds.iter().any(|b| (b.0, b.1) == (0, 3))
}

/// As if drawn: the atoms in another order, no names.
pub fn drawn(structure: &Structure, seed: usize) -> Structure {
    let n = structure.nodes.len();
    let step = (seed % n..).find(|s| (1..=n).filter(|k| (k * s) % n == 0).count() == 1).unwrap();
    let place = |i: usize| (i * step + seed) % n;
    let mut nodes = structure.nodes.clone();
    for (i, node) in structure.nodes.iter().enumerate() {
        nodes[place(i)] = node.clone();
    }
    Structure::new(nodes, structure.bonds.iter().map(|(a, b, o)| (place(*a), place(*b), *o)), false)
}

/// An engine that tries every way to connect the atoms. Good for seven atoms, hopeless for fifteen.
///
/// It uses the decided hydrogens and hybridisations and leaves everything else to the check of the app.
pub struct Naive;

impl Engine for Naive {
    fn name(&self) -> &'static str {
        "Naive"
    }

    fn abilities(&self) -> Abilities {
        Abilities { assigns_atoms: true, uses: vec![Part::Hydrogens, Part::Hybridisation] }
    }

    fn unavailable(&self) -> Option<String> {
        None
    }

    fn input(&self, _: &Problem, _: &Assignment, _: u32) -> Result<Input, Unable> {
        Ok(Input::default())
    }

    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End {
        let pi: Vec<u8> = task.assignment.hybrid.iter().map(|h| 3 - h).collect();
        // Hydrogens and double bonds take their share of the valence, the rest are neighbours.
        let room: Vec<u8> = task
            .problem
            .atoms
            .iter()
            .zip(&task.assignment.hydrogens)
            .zip(&pi)
            .map(|((a, h), pi)| {
                let usual = match a.element.as_str() {
                    "C" => 4,
                    "N" | "P" => 3,
                    _ => 2,
                };
                a.valence.unwrap_or(usual) - h - pi
            })
            .collect();
        let n = room.len();
        let pairs: Vec<(usize, usize)> = (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))).collect();
        let mut state = Trying { task, pairs, room, pi, bonds: Vec::new(), listed: 0, end: None };
        state.connect(0, take);
        state.end.unwrap_or(End::Complete)
    }
}

struct Trying<'a> {
    task: &'a Task<'a>,
    pairs: Vec<(usize, usize)>,
    room: Vec<u8>,
    pi: Vec<u8>,
    bonds: Vec<(usize, usize, u8)>,
    listed: u32,
    end: Option<End>,
}

impl Trying<'_> {
    fn connect(&mut self, at: usize, take: &mut dyn FnMut(Structure)) {
        if self.end.is_some() {
            return;
        }
        if self.task.cancel.is_cancelled() {
            self.end = Some(End::Cancelled);
        } else if Instant::now() >= self.task.deadline {
            self.end = Some(End::TimeLimit);
        }
        let Some(&(a, b)) = self.pairs.get(at) else {
            if self.room.iter().all(|r| *r == 0) && self.hangs_together() {
                self.double(0, take);
            }
            return;
        };
        // All pairs of the atoms before `a` are behind us.
        if self.room[..a].iter().any(|r| *r > 0) {
            return;
        }
        if self.room[a] > 0 && self.room[b] > 0 {
            self.room[a] -= 1;
            self.room[b] -= 1;
            self.bonds.push((a, b, 1));
            self.connect(at + 1, take);
            self.bonds.pop();
            self.room[a] += 1;
            self.room[b] += 1;
        }
        self.connect(at + 1, take);
    }

    fn double(&mut self, at: usize, take: &mut dyn FnMut(Structure)) {
        if self.end.is_some() {
            return;
        }
        if at == self.bonds.len() {
            if self.pi.iter().all(|p| *p == 0) {
                if self.listed == self.task.max_solutions {
                    self.end = Some(End::SolutionLimit);
                    return;
                }
                self.listed += 1;
                take(Structure::of(self.task.problem, self.task.assignment, self.bonds.iter().copied()));
            }
            return;
        }
        let (a, b, _) = self.bonds[at];
        for extra in 0..=self.pi[a].min(self.pi[b]) {
            self.pi[a] -= extra;
            self.pi[b] -= extra;
            self.bonds[at].2 = 1 + extra;
            self.double(at + 1, take);
            self.pi[a] += extra;
            self.pi[b] += extra;
        }
        self.bonds[at].2 = 1;
    }

    fn hangs_together(&self) -> bool {
        let mut reached = vec![false; self.room.len()];
        let mut open = vec![0];
        while let Some(i) = open.pop() {
            if !std::mem::replace(&mut reached[i], true) {
                open.extend(self.bonds.iter().filter(|b| b.0 == i).map(|b| b.1));
                open.extend(self.bonds.iter().filter(|b| b.1 == i).map(|b| b.0));
            }
        }
        reached.iter().all(|r| *r)
    }
}
