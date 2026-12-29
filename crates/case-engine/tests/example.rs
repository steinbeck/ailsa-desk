//! The example solved by hand (nmrXiv S3041, C14H18O2, CC-BY-4.0, doi:10.57992/nmrxiv.p232.s3041), round by round.
//!
//! The expected numbers come from an evaluation by hand with LSD 3.5.3 called directly. Needs LSD: set `AILSA_DESK_LSD` to
//! the program. Without it the tests say so and pass, except in CI, where `AILSA_DESK_REQUIRE_ENGINES` makes them fail.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use case_engine::problem::{AtomSpec, BondSpec, LinkKind, LinkSpec, Problem};
use case_engine::search::{Cancel, Limits, Outcome, SearchResult, search};
use std::path::PathBuf;
use std::time::Duration;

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

fn lsd() -> Option<PathBuf> {
    let found = std::env::var_os("AILSA_DESK_LSD").map(PathBuf::from).filter(|p| p.is_file());
    if found.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "AILSA_DESK_LSD does not name a program");
        eprintln!("skipped: AILSA_DESK_LSD is not set");
    }
    found
}

fn atoms() -> Vec<AtomSpec> {
    let atom = |element: &str, label: String, shift, hydrogens, hybrid| AtomSpec {
        element: element.into(),
        label,
        shift,
        hydrogens,
        hybrid,
        charge: 0,
        valence: None,
        or_valences: Vec::new(),
        class: None,
    };
    let mut atoms: Vec<AtomSpec> = SHIFTS
        .iter()
        .enumerate()
        .map(|(i, (shift, h, y))| atom("C", format!("C{}", i + 1), Some(*shift), vec![*h], vec![*y]))
        .collect();
    atoms.push(atom("O", "O1".into(), None, vec![0], vec![2]));
    atoms.push(atom("O", "O2".into(), None, vec![0], vec![3]));
    atoms
}

/// Numbers as in the LSD files of the evaluation, starting at 1.
fn links(kind: LinkKind, pairs: &[(usize, usize)]) -> Vec<LinkSpec> {
    pairs
        .iter()
        .map(|(a, b)| LinkSpec {
            id: format!("{kind:?}-{a}-{b}"),
            kind,
            a: vec![a - 1],
            b: vec![b - 1],
            used: true,
            reach: None,
        })
        .collect()
}

fn hmbc(pairs: &[(usize, usize)]) -> Vec<LinkSpec> {
    links(LinkKind::Hmbc, pairs)
}

fn bond(a: usize, b: usize) -> BondSpec {
    BondSpec { id: format!("bond-{a}-{b}"), a: a - 1, b: b - 1 }
}

/// Atoms, chain from COSY, correlations of the three methyl groups.
fn round1() -> Problem {
    let mut all = links(LinkKind::Cosy, &[(3, 5), (9, 11), (11, 8), (8, 14)]);
    all.extend(hmbc(&[
        (1, 12),
        (6, 12),
        (7, 12),
        (9, 12),
        (6, 13),
        (7, 13),
        (8, 13),
        (10, 13),
        (7, 14),
        (8, 14),
        (11, 14),
    ]));
    Problem { atoms: atoms(), hydrogens: Some(18), links: all, bredt: true, long_range_reach: 4, ..Problem::default() }
}

/// 199.95 ppm is the C=O.
fn round2a() -> Problem {
    let mut p = round1();
    p.bonds.push(bond(1, 15));
    p
}

/// All unambiguous correlations; both oxygen-bearing sp2 carbons named.
fn round6() -> Problem {
    let mut p = round2a();
    p.links.extend(hmbc(&[(2, 3), (4, 3), (5, 3), (2, 5), (4, 5), (3, 5), (1, 9), (6, 9)]));
    p.links.extend(hmbc(&[
        (2, 10),
        (4, 10),
        (6, 10),
        (7, 10),
        (8, 10),
        (6, 11),
        (8, 11),
        (9, 11),
        (7, 9),
        (11, 9),
        (8, 9),
        (12, 9),
    ]));
    p.bonds.extend([bond(3, 16), bond(2, 16)]);
    p
}

fn run(problem: &Problem, program: &std::path::Path) -> SearchResult {
    // A path with a space and an umlaut, as users have them.
    let folder = tempfile::Builder::new().prefix("Suche für ").tempdir().unwrap();
    let limits = Limits { time: Duration::from_secs(60), solutions: 20_000, combinations: 24, parallel: 4 };
    search(problem, program, folder.path(), limits, &Cancel::default(), &|_| {})
}

fn counts(problem: &Problem, program: &std::path::Path) -> (Outcome, usize, usize) {
    let result = run(problem, program);
    assert!(result.message.is_none(), "{:?}", result.message);
    (result.outcome, result.assignments(), result.candidates.len())
}

#[test]
fn rounds_give_the_numbers_found_by_hand() {
    let Some(lsd) = lsd() else { return };
    assert_eq!(counts(&round1(), &lsd), (Outcome::Solutions, 172, 45));
    assert_eq!(counts(&round2a(), &lsd), (Outcome::Solutions, 36, 10));
    assert_eq!(counts(&round6(), &lsd), (Outcome::Solutions, 2, 2));
}

#[test]
fn the_correlation_over_four_bonds() {
    let Some(lsd) = lsd() else { return };
    // 0.93 / 163.11 as an ordinary correlation: nothing fits.
    let mut ordinary = round6();
    ordinary.links.extend(hmbc(&[(2, 13)]));
    assert_eq!(counts(&ordinary, &lsd), (Outcome::NoSolution, 0, 0));
    // Up to four bonds: exactly one structure. This one link is relaxed, all others keep their reach.
    let mut relaxed = round6();
    relaxed.links.extend(hmbc(&[(2, 13)]));
    relaxed.links.last_mut().unwrap().reach = Some((2, 4));
    assert_eq!(counts(&relaxed, &lsd), (Outcome::Solutions, 1, 1));
}

#[test]
fn relaxing_one_link_does_not_relax_the_others() {
    let Some(lsd) = lsd() else { return };
    // Three weak peaks for which LSD alone returned 3, 2 and 2 structures, because it spent the exception elsewhere.
    for pair in [(5, 10), (1, 10), (1, 5)] {
        let mut p = round6();
        p.links.extend(hmbc(&[pair]));
        p.links.last_mut().unwrap().reach = Some((2, 4));
        let result = run(&p, &lsd);
        assert!(result.candidates.len() <= 2, "{pair:?}: {}", result.candidates.len());
        assert!(result.outcome.is_complete());
    }
}

#[test]
fn a_misleading_peak_gives_exactly_one_wrong_structure() {
    let Some(lsd) = lsd() else { return };
    let right = run(
        &{
            let mut p = round6();
            p.links.extend(hmbc(&[(1, 5)]));
            p
        },
        &lsd,
    );
    let wrong = run(
        &{
            let mut p = round6();
            p.links.extend(hmbc(&[(5, 10)]));
            p
        },
        &lsd,
    );
    assert_eq!((right.candidates.len(), wrong.candidates.len()), (1, 1));
    assert_ne!(right.candidates[0].identity, wrong.candidates[0].identity);
}

#[test]
fn a_proton_of_either_of_two_carbons() {
    let Some(lsd) = lsd() else { return };
    // 2.66 ppm belongs to C-9 or C-10; LSD cannot say so, the check afterwards can.
    let mut p = round2a();
    let open = run(&p, &lsd).candidates.len();
    p.links.push(LinkSpec {
        id: "either".into(),
        kind: LinkKind::Hmbc,
        a: vec![1],
        b: vec![8, 9],
        used: true,
        reach: None,
    });
    let result = run(&p, &lsd);
    assert!(result.combinations[0].input.weakened.contains(&"either".to_owned()));
    let each: Vec<usize> = [9, 10]
        .iter()
        .map(|b| {
            let mut q = round2a();
            q.links.extend(hmbc(&[(2, *b)]));
            run(&q, &lsd).candidates.len()
        })
        .collect();
    assert!(result.candidates.len() < open, "the link has no effect");
    assert!(result.candidates.len() >= *each.iter().max().unwrap() && result.candidates.len() <= each.iter().sum());
}

#[test]
fn a_list_of_exactly_the_allowed_length_is_complete() {
    let Some(lsd) = lsd() else { return };
    for (allowed, expected) in [(172, Outcome::Solutions), (171, Outcome::SolutionLimit)] {
        let limits = Limits { time: Duration::from_secs(60), solutions: allowed, combinations: 24, parallel: 2 };
        let folder = tempfile::tempdir().unwrap();
        let found = search(&round1(), &lsd, folder.path(), limits, &Cancel::default(), &|_| {});
        assert_eq!(found.outcome, expected, "{allowed}");
    }
}

#[test]
fn endings_are_told_apart() {
    let Some(lsd) = lsd() else { return };
    let limits = Limits { time: Duration::from_secs(60), solutions: 10, combinations: 24, parallel: 2 };
    let folder = tempfile::tempdir().unwrap();
    let few = search(&round1(), &lsd, folder.path(), limits, &Cancel::default(), &|_| {});
    assert_eq!(few.outcome, Outcome::SolutionLimit);

    // No correlations at all: far too many structures for half a second.
    let mut open = round1();
    open.links.clear();
    let short = Limits { time: Duration::from_millis(500), solutions: 10_000_000, combinations: 24, parallel: 2 };
    let folder = tempfile::tempdir().unwrap();
    let late = search(&open, &lsd, folder.path(), short, &Cancel::default(), &|_| {});
    assert_eq!(late.outcome, Outcome::TimeLimit);
    assert!(late.seconds < 5.0, "stopped after {} s", late.seconds);

    let cancel = Cancel::default();
    let folder = tempfile::tempdir().unwrap();
    let long = Limits { time: Duration::from_secs(60), ..short };
    let stopped = search(&open, &lsd, folder.path(), long, &cancel, &|p| {
        // Not only when the first structure is there: on a busy machine that may take longer than the limit.
        if p.seconds > 0.2 {
            cancel.cancel();
        }
    });
    assert_eq!(stopped.outcome, Outcome::Cancelled);

    // Whoever stops a search with a long list of solutions does not wait until all of it is read. A chain of twenty carbons
    // has more than a hundred thousand after three seconds.
    let carbon = |n: usize| common::atom("C", &format!("C{n}"), None, &[if n == 1 || n == 20 { 3 } else { 2 }], &[3]);
    let chain = Problem { atoms: (1..21).map(carbon).collect(), hydrogens: Some(42), ..Problem::default() };
    let cancel = Cancel::default();
    let folder = tempfile::tempdir().unwrap();
    let pressed = std::sync::Mutex::new(None);
    search(&chain, &lsd, folder.path(), long, &cancel, &|p| {
        if p.seconds > 2.5 && !cancel.is_cancelled() {
            *pressed.lock().unwrap() = Some(std::time::Instant::now());
            cancel.cancel();
        }
    });
    let waited = pressed.lock().unwrap().unwrap().elapsed();
    assert!(waited < Duration::from_secs(3), "{waited:?} after it was stopped");

    // The engine rejects a line it does not know.
    let mut unknown = round1();
    unknown.extra_lsd = "SYME 1 2".into();
    let folder = tempfile::tempdir().unwrap();
    let refused = search(&unknown, &lsd, folder.path(), limits, &Cancel::default(), &|_| {});
    assert_eq!(refused.outcome, Outcome::Refused);
    assert!(refused.message.unwrap().contains("error"));

    let folder = tempfile::tempdir().unwrap();
    let missing =
        search(&round1(), &folder.path().join("no such program"), folder.path(), limits, &Cancel::default(), &|_| {});
    assert_eq!(missing.outcome, Outcome::NotRun);
}

#[test]
fn open_alternatives_are_searched_in_combinations() {
    let Some(lsd) = lsd() else { return };
    // As if DEPT were missing for two carbons, and nothing known about the oxygens.
    let mut p = round6();
    p.bonds.clear();
    p.atoms[7].hydrogens = vec![1, 2];
    p.atoms[8].hydrogens = vec![1, 2];
    for o in [14, 15] {
        p.atoms[o].hydrogens = vec![0, 1];
        p.atoms[o].hybrid = vec![2, 3];
    }
    let result = run(&p, &lsd);
    assert!(result.combinations.len() > 1);
    assert!(result.outcome.is_complete(), "{:?} {:?}", result.outcome, result.message);
    let decided = run(&round6(), &lsd);
    for candidate in &decided.candidates {
        assert!(result.candidates.iter().any(|c| c.identity == candidate.identity), "a solution was lost");
    }
}
