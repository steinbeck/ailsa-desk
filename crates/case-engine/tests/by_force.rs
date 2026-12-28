//! The questions about a problem against an engine that tries everything, on small molecules and random correlations.
//! Needs no program.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

mod common;

use case_engine::graph::{Node, Structure};
use case_engine::insight::{
    Answer, ConflictOptions, Lab, Obstacle, Reading, assumptions, common as shared, conflict, next_evidence, obstacles,
    stability, what_if,
};
use case_engine::problem::{BondSpec, Count, LinkKind, LinkSpec, Problem, RuleSpec, Statement};
use case_engine::search::{Cancel, Candidate, Limits, Outcome, SearchResult, search_with};
use common::{LIMITS, Naive, atom, bond, hmbc, link, round};
use proptest::prelude::*;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fn search(problem: &Problem) -> SearchResult {
    let folder = tempfile::tempdir().unwrap();
    search_with(&Naive, problem, folder.path(), LIMITS, &Cancel::default(), &|_| {})
}

fn fits(problem: &Problem) -> bool {
    let result = search(problem);
    assert!(result.outcome.is_complete() || result.outcome == Outcome::Refused, "{:?}", result.message);
    !result.candidates.is_empty()
}

/// C6H12O with five kinds of carbon, all decided: CH3, CH3, CH2, CH2, CH, CO as in 3-methylpentan-2-one and its isomers.
fn ketone(pairs: &[(usize, usize)], cosy: &[(usize, usize)]) -> Problem {
    let carbon = |n: u8, h: u8, y: u8| atom("C", &format!("C{n}"), Some(f64::from(n)), &[h], &[y]);
    let atoms = vec![
        carbon(1, 0, 2),
        carbon(2, 1, 3),
        carbon(3, 2, 3),
        carbon(4, 3, 3),
        carbon(5, 3, 3),
        carbon(6, 3, 3),
        atom("O", "O1", None, &[0], &[2]),
    ];
    let mut links = hmbc(pairs);
    links.extend(cosy.iter().map(|(a, b)| link(LinkKind::Cosy, *a, *b)));
    links.sort_by(|a, b| a.id.cmp(&b.id));
    links.dedup();
    Problem { atoms, hydrogens: Some(12), links, bonds: vec![bond(1, 7)], ..Problem::default() }
}

/// Smallest sets of statements without which something fits, by trying all sets.
fn smallest_corrections(problem: &Problem) -> (usize, BTreeSet<Vec<Statement>>) {
    let all = problem.statements();
    let mut sets: Vec<Vec<usize>> = vec![Vec::new()];
    for size in 0..=all.len() {
        let found: BTreeSet<Vec<Statement>> = sets
            .iter()
            .filter(|set| fits(&set.iter().fold(problem.clone(), |p, i| p.without(&all[*i]))))
            .map(|set| set.iter().map(|i| all[*i].clone()).collect())
            .collect();
        if !found.is_empty() {
            return (size, found);
        }
        sets = sets
            .iter()
            .flat_map(|set| (set.last().map_or(0, |i| i + 1)..all.len()).map(move |i| [&set[..], &[i]].concat()))
            .collect();
    }
    panic!("the atoms alone do not fit");
}

fn pairs() -> impl Strategy<Value = Vec<(usize, usize)>> {
    // Carbons 1 to 6, protons on 2 to 6.
    let pair = (1usize..=6, 2usize..=6).prop_filter("same atom", |(a, b)| a != b);
    prop::collection::vec(pair, 3..9)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn conflicts_are_found_completely(hmbc in pairs(), cosy in prop::collection::vec((2usize..=3, 4usize..=6), 0..3)) {
        let mut p = ketone(&hmbc, &cosy);
        p.rules.push(RuleSpec {
            id: "rule".into(),
            atoms: vec![1],
            count: Count::AtLeast,
            n: 1,
            of: case_engine::problem::AtomSet::Atoms(vec![3]),
        });
        p.forbidden_rings = vec![3];
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab { engine: &Naive, folder: folder.path(), limits: LIMITS, cancel: &Cancel::default() };
        let found = conflict(&lab, &p, &ConflictOptions::default(), &|_| {}).unwrap();
        let (size, sets) = smallest_corrections(&p);
        if size == 0 {
            prop_assert_eq!(found.whole, Some(Answer::Fits));
            return Ok(());
        }
        prop_assert_eq!(found.whole, Some(Answer::Nothing));
        let singles: BTreeSet<Vec<Statement>> = found.singles.list.iter().map(|s| vec![s.clone()]).collect();
        prop_assert!(found.singles.complete);
        prop_assert_eq!(&singles, if size == 1 { &sets } else { &BTreeSet::new() });
        let together: BTreeSet<Vec<Statement>> = found.together.list.iter().cloned().collect();
        match size {
            1 => prop_assert!(together.is_empty()),
            2 => {
                prop_assert_eq!(&together, &sets);
                prop_assert!(found.together.complete);
            }
            // Only sets of three links are looked for; others may turn up on the way.
            3 => {
                let hmbc = |s: &Statement| matches!(s, Statement::Link { id } if id.starts_with("hmbc"));
                prop_assert!(together.is_subset(&sets));
                prop_assert!(sets.iter().filter(|set| set.iter().all(hmbc)).all(|set| together.contains(set)));
                prop_assert!(!found.together.complete);
            }
            _ => prop_assert!(together.is_empty() && !found.together.complete),
        }
        // The contradictory set: nothing fits it, but something fits as soon as any part is left out.
        let core = found.core.unwrap();
        prop_assert!(core.irreducible);
        let only = |keep: &[Statement]| {
            p.statements().iter().filter(|s| !keep.contains(s)).fold(p.clone(), |p, s| p.without(s))
        };
        prop_assert!(!fits(&only(&core.statements)));
        for i in 0..core.statements.len() {
            let mut less = core.statements.clone();
            less.remove(i);
            prop_assert!(fits(&only(&less)), "{} is superfluous", core.statements[i]);
        }
        // What counting alone finds is always true.
        for obstacle in obstacles(&p) {
            prop_assert!(!fits(&p), "{:?}", obstacle);
        }
    }

    #[test]
    fn what_if_and_stability_count_right(pairs in pairs(), unused in any::<u16>(), open in any::<bool>()) {
        let mut p = ketone(&pairs, &[(3, 4)]);
        for (i, l) in p.links.iter_mut().enumerate() {
            l.used = unused >> i & 1 == 0;
        }
        if open {
            // Two carbons may have exchanged a hydrogen; one of them may then have none for a link.
            p.atoms[1].hydrogens = vec![0, 1, 2];
            p.atoms[2].hydrogens = vec![1, 2, 3];
        }
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab { engine: &Naive, folder: folder.path(), limits: LIMITS, cancel: &Cancel::default() };
        let ids: Vec<String> = p.links.iter().map(|l| l.id.clone()).collect();
        for (i, answer) in what_if(&lab, &p, &ids, &[4], &|_| {}).unwrap().iter().enumerate() {
            for r in &answer.readings {
                let mut alone = p.clone();
                let least = if alone.links[i].kind == LinkKind::Hmbc { 2 } else { 3 };
                (alone.links[i].used, alone.links[i].reach) = match r.reading {
                    Reading::Ordinary => (true, None),
                    Reading::UpTo { bonds } => (true, Some((least, bonds))),
                    Reading::NotUsed => (false, None),
                };
                let direct = search(&alone);
                prop_assert_eq!((r.count.structures, r.count.assignments), (direct.candidates.len(), direct.assignments()));
            }
        }
        // Every structure that needs k long correlations appears in stage k, and not before.
        let stages = stability(&lab, &p, 2, 4, &|_| {}).unwrap();
        let mut free = p.clone();
        free.links.iter_mut().for_each(|l| l.used = false);
        let everything = search(&free);
        for stage in &stages {
            let expected: BTreeSet<&String> = everything.candidates.iter().filter(|c| c.assignments.iter().any(|s| {
                let long = lengths(&p, s);
                long.iter().all(|l| *l) && long.len() <= usize::from(stage.allowed)
            })).map(|c| &c.identity).collect();
            let found: BTreeSet<&String> = stage.result.candidates.iter().map(|c| &c.identity).collect();
            prop_assert_eq!(found, expected, "stage {}", stage.allowed);
        }
    }
}

/// For each used link longer than usual: is it one bond too long (and not more)?
fn lengths(p: &Problem, s: &Structure) -> Vec<bool> {
    let near = s.neighbours();
    let apart = |a: usize, b: usize| {
        let mut reached = BTreeSet::from([a]);
        (0..10).find(|_| {
            let there = reached.contains(&b);
            let next: Vec<usize> = reached.iter().flat_map(|i| near[*i].iter().map(|n| n.0)).collect();
            reached.extend(next);
            there
        })
    };
    let proton = |i: usize| s.nodes[i].hydrogens > 0;
    let used = p.links.iter().filter(|l| l.used);
    used.filter_map(|l| {
        let (a, b) = (l.a[0], l.b[0]);
        if !proton(b) || (l.kind == LinkKind::Cosy && !proton(a)) {
            return Some(false);
        }
        let usual = if l.kind == LinkKind::Hmbc { 2 } else { 1 };
        apart(a, b).filter(|d| *d > usual).map(|d| d == usual + 1)
    })
    .collect()
}

#[test]
fn assumptions_open_what_was_decided() {
    // Acetic acid, all decided. Without "C2 is CH3" and with C1 open as well, HCOO-CH3 is possible, but one count alone
    // is fixed by the formula.
    let mut p = Problem {
        atoms: vec![
            atom("C", "C1", Some(178.0), &[0], &[2]),
            atom("C", "C2", Some(21.0), &[3], &[3]),
            atom("O", "O1", None, &[0], &[2]),
            atom("O", "O2", None, &[1], &[3]),
        ],
        hydrogens: Some(4),
        ..Problem::default()
    };
    let folder = tempfile::tempdir().unwrap();
    let lab = Lab { engine: &Naive, folder: folder.path(), limits: LIMITS, cancel: &Cancel::default() };
    let hydrogens = Statement::Hydrogens { atom: 3 };
    let (with, carried) = assumptions(&lab, &p, &p.decisions(), &|_| {}).unwrap();
    assert_eq!(with.structures, 1);
    let of = |s: &Statement, list: &[case_engine::insight::Carried]| {
        list.iter().find(|c| c.statement == *s).unwrap().clone()
    };
    assert!(of(&hydrogens, &carried).forced);
    p.atoms[0].hydrogens = vec![0, 1];
    let (with, carried) = assumptions(&lab, &p, &p.decisions(), &|_| {}).unwrap();
    assert_eq!(with.structures, 1);
    let oxygen = of(&hydrogens, &carried);
    assert_eq!((oxygen.forced, oxygen.complete, oxygen.without.structures, oxygen.more), (false, true, 2, 1));
}

#[test]
fn obstacles_name_place_and_numbers() {
    let good = ketone(&[(1, 4)], &[]);
    assert_eq!(obstacles(&good), []);
    let change = |f: &dyn Fn(&mut Problem)| {
        let mut p = good.clone();
        f(&mut p);
        let found = obstacles(&p);
        assert!(!fits(&p), "{found:?}");
        found
    };
    assert_eq!(change(&|p| p.hydrogens = Some(14)), [Obstacle::HydrogenBalance { least: 12, most: 12, needed: 14 }]);
    let open = change(&|p| {
        p.atoms[2].hydrogens = vec![1, 2];
        p.hydrogens = Some(10);
    });
    assert_eq!(open, [Obstacle::HydrogenBalance { least: 11, most: 12, needed: 10 }]);
    assert!(change(&|p| p.atoms[1].hybrid = vec![2]).contains(&Obstacle::OddSp2 { atoms: vec![0, 1, 6] }));
    let odd = change(&|p| {
        p.atoms[1].hydrogens = vec![2];
        p.hydrogens = None;
    });
    assert_eq!(odd, [Obstacle::OddValences { places: 11 }, Obstacle::NotConnected { places: 11, needed: 12 }]);
    assert_eq!(change(&|p| p.atoms[6].hydrogens = vec![2]), [Obstacle::Valence { atom: 6 }]);
    let bonds: Vec<BondSpec> = vec![bond(1, 7), bond(7, 2), bond(7, 1)];
    let full = change(&|p| p.bonds.clone_from(&bonds));
    let statements = vec![Statement::Bond { id: "bond-1-7".into() }, Statement::Bond { id: "bond-7-2".into() }];
    assert_eq!(full, [Obstacle::TooManyNeighbours { atom: 6, room: 1, statements }]);
    let link = LinkSpec { used: true, ..hmbc(&[(4, 1)]).remove(0) };
    assert_eq!(
        change(&|p| p.links.push(link.clone())),
        [Obstacle::NoProton { link: "hmbc-4-1".into(), atoms: vec![0] }]
    );
    // CH3-4 sees two different neighbours in COSY.
    let cosy = change(&|p| p.links = ketone(&[], &[(2, 4), (3, 4)]).links);
    assert!(matches!(&cosy[..], [Obstacle::TooManyPartners { atom: 3, most: 1, partners, .. }] if partners == &[1, 2]));
    let mut unknown = good.clone();
    unknown.bonds.push(bond(1, 40));
    assert_eq!(obstacles(&unknown), [Obstacle::UnknownAtom { statement: Statement::Bond { id: "bond-1-40".into() } }]);
}

#[test]
fn an_unfinished_search_is_never_a_no() {
    // Round 5c is far too large for trying everything.
    let mut p = round(4);
    p.links.extend(hmbc(&[(1, 5), (5, 10)]));
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits { time: Duration::from_millis(600), ..LIMITS };
    let cancel = Cancel::default();
    let lab = Lab { engine: &Naive, folder: folder.path(), limits, cancel: &cancel };
    let started = Instant::now();
    let found = conflict(&lab, &p, &ConflictOptions::default(), &|_| {}).unwrap();
    assert_eq!(found.whole, Some(Answer::Unknown { because: Outcome::TimeLimit }));
    assert!(found.singles.list.is_empty() && !found.singles.complete && found.core.is_none() && !found.complete);
    let ids = vec!["hmbc-1-5".to_owned(), "hmbc-5-10".to_owned()];
    let answers = what_if(&lab, &p, &ids, &[4], &|_| {}).unwrap();
    assert!(
        answers.iter().flat_map(|a| &a.readings).all(|r| r.count.outcome == Outcome::TimeLimit && !r.count.derived)
    );
    let (_, carried) = assumptions(&lab, &p, &p.statements()[..3], &|_| {}).unwrap();
    assert!(carried.iter().all(|c| !c.complete));
    assert!(started.elapsed() < Duration::from_secs(8), "{:?}", started.elapsed());
    cancel.cancel();
    let stages = stability(&lab, &p, 2, 4, &|_| {}).unwrap();
    assert_eq!(stages.iter().map(|s| s.result.outcome).collect::<Vec<_>>(), [Outcome::Cancelled; 3]);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    // A run limit is no answer either.
    let small = ketone(&[(1, 4), (2, 4), (3, 4), (5, 4), (6, 4)], &[]);
    let lab = Lab { limits: LIMITS, cancel: &Cancel::default(), ..lab };
    let options = ConflictOptions { most_runs: 3, ..ConflictOptions::default() };
    let found = conflict(&lab, &small, &options, &|_| {}).unwrap();
    assert!(found.runs <= 3 && !found.complete, "{found:#?}");
}

#[test]
fn interchangeable_atoms_are_taken_as_one() {
    // Two ether oxygens nothing is known about: whichever number the engine gives them, C1 has a bond to "an oxygen".
    let mut atoms = vec![atom("C", "C1", Some(60.0), &[3], &[3]), atom("C", "C2", Some(55.0), &[3], &[3])];
    atoms.extend([
        atom("C", "C3", Some(97.0), &[2], &[3]),
        atom("O", "O1", None, &[0], &[3]),
        atom("O", "O2", None, &[0], &[3]),
    ]);
    let mut p = Problem { atoms, hydrogens: Some(8), ..Problem::default() };
    p.rules.push(RuleSpec {
        id: "each methyl on oxygen".into(),
        atoms: vec![0, 1],
        count: Count::Exactly,
        n: 1,
        of: case_engine::problem::AtomSet::Element("O".into()),
    });
    let result = search(&p);
    let found = shared(&p, &result.candidates, 1.0);
    let bonds: Vec<(usize, usize, usize)> = found.bonds.iter().map(|b| (b.a, b.b, b.always)).collect();
    assert_eq!(result.candidates.len(), 1);
    assert_eq!(bonds, [(0, 3, 1), (1, 3, 1), (2, 3, 1)]);
    assert_eq!(found.changeable, []);
}

/// 10 000 candidates with 30 atoms: a chain with branches and rings that differ from one to the next.
fn many() -> (Problem, Vec<Candidate>) {
    let atoms: Vec<_> = (0..30)
        .map(|i| {
            let element = if i % 7 == 6 { "O" } else { "C" };
            atom(element, element, Some(f64::from(i)), &[u8::try_from(i % 3).unwrap()], &[3])
        })
        .collect();
    let nodes: Vec<Node> =
        atoms.iter().map(|a| Node { element: a.element.clone(), hydrogens: a.hydrogens[0], charge: 0 }).collect();
    let mut state = 7u64;
    let mut next = |n: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(state >> 33).unwrap() % n
    };
    let candidates = (0..10_000).map(|i| {
        let mut bonds: Vec<(usize, usize, u8)> = (1..30).map(|k| (k, k - 1 - next(k.min(3)), 1)).collect();
        for _ in 0..4 {
            let a = next(30);
            bonds.push((a, (a + 2 + next(6)) % 30, 1));
        }
        Candidate { identity: i.to_string(), assignments: vec![Structure::new(nodes.clone(), bonds, true)] }
    });
    (Problem { atoms, ..Problem::default() }, candidates.collect())
}

#[test]
fn ten_thousand_candidates_in_less_than_a_second() {
    let (p, candidates) = many();
    let started = Instant::now();
    let found = shared(&p, &candidates, 0.5);
    let first = started.elapsed();
    let evidence = next_evidence(&p, &candidates, 50);
    let both = started.elapsed();
    // The numbers are right: recounted for the first entries in the plainest way.
    let bond = &found.bonds[0];
    let has = |c: &&Candidate, a: usize, b: usize| c.assignments[0].distances().between(a, b);
    assert_eq!(bond.always, candidates.iter().filter(|c| has(c, bond.a, bond.b) == 1).count());
    let e = &evidence[0];
    let reach = if e.kind == LinkKind::Hmbc { 2 } else { 1 };
    assert_eq!(e.always, candidates.iter().filter(|c| has(c, e.a, e.b) <= reach).count());
    assert_eq!((e.sometimes, e.always + e.never), (0, 10_000));
    assert_eq!(found.rings.iter().map(|r| r.candidates).sum::<usize>(), 10_000);
    // The limit holds for the program as shipped; without optimisation everything takes many times as long.
    println!("common {first:?}, with next_evidence {both:?}");
    let allowed = if cfg!(debug_assertions) { 60.0 } else { 1.0 };
    assert!(both.as_secs_f64() < allowed, "common {first:?}, both {both:?}");
}
