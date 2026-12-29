//! What cannot be searched, and what was only not searched: two different things, and neither is a contradiction.
//!
//! Needs LSD, see `example.rs`.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use case_engine::engine::Unable;
use case_engine::lsd::Lsd;
use case_engine::problem::{AtomSet, AtomSpec, Count, LinkKind, Problem, RuleSpec};
use case_engine::search::{Cancel, Limits, Outcome, SearchResult, search_with};
use common::{LIMITS, atom, link, program};
use std::time::{Duration, Instant};

fn search(p: &Problem, limits: Limits) -> Option<SearchResult> {
    let engine = Lsd::new(&program("AILSA_DESK_LSD")?);
    let folder = tempfile::tempdir().unwrap();
    Some(search_with(&engine, p, folder.path(), limits, &Cancel::default(), &|_| {}))
}

#[test]
fn a_large_number_of_alternatives_is_no_contradiction() {
    // 24 carbons, 22 of them CH or CH3, and one that is sp2 or sp3. As sp2 it would be alone, which shows only at the end:
    // whoever goes through all alternatives in order runs out of steps in the half that leads nowhere.
    let c = |n: usize, h: &[u8], y: &[u8]| atom("C", &format!("C{n}"), Some(60.0 - f64::from(n as u32)), h, y);
    let mut atoms = vec![c(1, &[0], &[2, 3])];
    atoms.extend((2..25).map(|n| c(n, &[1, 3], &[3])));
    atoms.push(c(25, &[1], &[3]));
    let p = Problem { atoms, hydrogens: Some(24 + 2 * 12), ..Problem::default() };
    let begin = Instant::now();
    let found = p.combinations(24);
    assert!(found.list.len() == 24 && begin.elapsed() < Duration::from_secs(5), "{} found", found.list.len());
    let Some(result) = search(&p, Limits { time: Duration::from_secs(3), ..LIMITS }) else { return };
    assert!(!matches!(result.outcome, Outcome::Refused | Outcome::NoSolution), "{:?}", result.message);
}

#[test]
fn a_reading_the_engine_does_not_take_leaves_the_others() {
    // Dimethyl sulfone, and nobody has said whether sulfur has double bonds. With six single bonds LSD does not take it.
    let with = |hybrid: Vec<u8>| {
        let mut sulfur = atom("S", "S1", None, &[0], &hybrid);
        sulfur.valence = Some(6);
        let methyl = |n: u8| atom("C", &format!("C{n}"), Some(40.0), &[3], &[3]);
        let oxygen = |n: u8| atom("O", &format!("O{n}"), None, &[0], &[2]);
        let atoms: Vec<AtomSpec> = vec![methyl(1), methyl(2), sulfur, oxygen(1), oxygen(2)];
        Problem { atoms, hydrogens: Some(6), ..Problem::default() }
    };
    let Some(open) = search(&with(vec![1, 3]), LIMITS) else { return };
    let without = |r: &SearchResult| matches!(&r.unable, Some(Unable::WithoutDoubleBonds { bonds: 6, .. }));
    assert_eq!((open.outcome, open.candidates.len()), (Outcome::CombinationLimit, 1), "{:?}", open.message);
    assert!(without(&open));
    let single = search(&with(vec![3]), LIMITS).unwrap();
    assert_eq!(single.outcome, Outcome::Refused);
    assert!(without(&single), "{:?}", single.message);
}

#[test]
fn a_problem_too_long_for_the_engine_is_said_to_be_that() {
    let carbon = |n: usize| atom("C", &format!("C{n}"), None, &[if n == 1 || n == 95 { 3 } else { 2 }], &[3]);
    let mut p = Problem { atoms: (1..96).map(carbon).collect(), hydrogens: Some(192), ..Problem::default() };
    p.links = (1..95).map(|n| link(LinkKind::Cosy, n, n + 1)).collect();
    p.rules = (2..42)
        .map(|n| RuleSpec {
            id: format!("rule-{n}"),
            atoms: vec![n],
            count: Count::Exactly,
            n: 2,
            of: AtomSet::Element("C".into()),
        })
        .collect();
    let Some(result) = search(&p, LIMITS) else { return };
    assert_eq!(result.outcome, Outcome::Refused);
    assert!(matches!(result.unable, Some(Unable::TooManyStatements { most: 300, .. })), "{:?}", result.message);
}
