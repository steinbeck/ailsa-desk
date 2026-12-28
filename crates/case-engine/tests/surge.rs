//! Surge as an engine. The numbers of isomers are published ones. Needs Surge 2: set `AILSA_DESK_SURGE` to the program.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use case_engine::engine::{Engine, Part};
use case_engine::formula::Formula;
use case_engine::insight::{InsightError, Lab, stability};
use case_engine::lsd::Lsd;
use case_engine::problem::{AtomSpec, FragmentAtom, FragmentSpec, Problem};
use case_engine::search::{Cancel, Limits, Outcome, SearchResult, search_with};
use case_engine::surge::Surge;
use common::{LIMITS, Naive, atom, hmbc, program, round};
use std::time::{Duration, Instant};

fn surge() -> Option<Surge> {
    program("AILSA_DESK_SURGE").map(|p| Surge::new(&p))
}

fn run(engine: &dyn Engine, problem: &Problem, limits: Limits) -> SearchResult {
    let folder = tempfile::Builder::new().prefix("Isomere für ").tempdir().unwrap();
    search_with(engine, problem, folder.path(), limits, &Cancel::default(), &|_| {})
}

/// Atoms about which nothing is known but the formula.
fn open(formula: &str) -> Problem {
    let formula = Formula::parse(formula).unwrap();
    let atoms = formula.elements().filter(|(e, _)| *e != "H").flat_map(|(element, n)| {
        let hydrogens: &[u8] = if element == "C" { &[0, 1, 2, 3, 4] } else { &[0, 1, 2, 3] };
        std::iter::repeat_n(atom(element, element, None, hydrogens, &[1, 2, 3]), n as usize)
    });
    Problem { atoms: atoms.collect(), hydrogens: Some(formula.count("H")), ..Problem::default() }
}

#[test]
fn numbers_of_isomers_as_published() {
    let Some(surge) = surge() else { return };
    for (formula, isomers) in [
        // Alkanes, OEIS A000602.
        ("C4H10", 2),
        ("C10H22", 75),
        ("C15H32", 4_347),
        ("C20H42", 366_319),
        // Counted by MOLGEN 5.0 and MAYGEN: Yirik, Sorokina, Steinbeck, J. Cheminform. 2021, 13, 48, tables 3 and 4.
        ("C7H10O4", 1_428_242),
        ("C9H7N", 2_521_767),
        ("C5H6N2O3", 4_513_867),
        // Manual and description of Surge 2.0.
        ("C8H11NO", 2_123_287),
        ("C10H16O", 452_458),
    ] {
        let counted = surge.count(&Formula::parse(formula).unwrap(), Duration::from_secs(50), &Cancel::default());
        assert_eq!(counted, Ok(isomers), "{formula}");
    }
}

#[test]
fn lists_what_it_counts() {
    let Some(surge) = surge() else { return };
    for formula in ["C10H22", "C5H8O", "C4H7NO", "CH4O", "C6H6"] {
        let result = run(&surge, &open(formula), LIMITS);
        let count =
            surge.count(&Formula::parse(formula).unwrap(), Duration::from_secs(10), &Cancel::default()).unwrap();
        assert_eq!(result.outcome, Outcome::Solutions, "{formula}: {:?}", result.message);
        assert_eq!(u64::from(result.combinations[0].solutions), count, "{formula}");
        assert!(result.removed.is_empty());
        // Isomers that differ in the place of double bonds only are one candidate: a few of C6H6, none of the others.
        assert_eq!(result.candidates.len() < count as usize, formula == "C6H6", "{formula}");
    }
}

#[test]
fn says_what_it_leaves_aside() {
    let Some(surge) = surge() else { return };
    let mut p = open("C4H8O");
    p.links = hmbc(&[(1, 2)]);
    p.bonds = vec![common::bond(1, 3)];
    p.bredt = true;
    p.forbidden_rings = vec![3, 7];
    let result = run(&surge, &p, LIMITS);
    let unused: Vec<(Part, Vec<String>, bool)> =
        result.unused.iter().map(|u| (u.part, u.ids.clone(), u.checked)).collect();
    assert_eq!(
        unused,
        [
            (Part::Hydrogens, vec![], true),
            (Part::Hybridisation, vec![], true),
            (Part::Links, vec!["hmbc-1-2".to_owned()], false),
            (Part::Bonds, vec!["bond-1-3".to_owned()], false),
            (Part::Bredt, vec!["bredt".to_owned()], false),
        ]
    );
    assert_eq!(result.combinations[0].input.weakened, ["ring:7"]);
    assert!(result.candidates.iter().all(|c| !c.assignments[0].assigned && !c.assignments[0].has_ring_of(3)));
    // LSD uses everything.
    assert!(Lsd::new("nowhere".as_ref()).abilities().unused(&p).is_empty());
    // Questions about named atoms are refused instead of answered with nonsense.
    let folder = tempfile::tempdir().unwrap();
    let lab = Lab { engine: &surge, folder: folder.path(), limits: LIMITS, cancel: &Cancel::default() };
    assert_eq!(stability(&lab, &p, 1, 4, &|_| {}), Err(InsightError::AtomsNotAssigned("Surge")));
}

fn c6h10o() -> Vec<AtomSpec> {
    vec![
        atom("C", "C1", None, &[0], &[2]),
        atom("C", "C2", None, &[0], &[2]),
        atom("C", "C3", None, &[1], &[2]),
        atom("C", "C4", None, &[3], &[3]),
        atom("C", "C5", None, &[3], &[3]),
        atom("C", "C6", None, &[3], &[3]),
        atom("O", "O1", None, &[0], &[2]),
    ]
}

#[test]
fn three_engines_one_answer() {
    let Some(surge) = surge() else { return };
    // Without statements about single atoms Surge, LSD and trying everything must leave the same structures: Surge from
    // the formula and the check of the kinds of atoms, the others from the atoms.
    let fragment = |required, elements: &[&str], hydrogens: &[u8], bonds: &[(usize, usize, u8)]| FragmentSpec {
        id: "f".into(),
        name: String::new(),
        required,
        atoms: elements
            .iter()
            .map(|e| FragmentAtom {
                element: Some((*e).into()),
                hybrid: vec![2],
                hydrogens: hydrogens.to_vec(),
                is: None,
            })
            .collect(),
        bonds: bonds.to_vec(),
    };
    let enone = fragment(true, &["C", "C", "O"], &[0], &[(0, 1, 1), (1, 2, 2)]);
    let no_aldehyde = fragment(false, &["C", "O"], &[0, 1], &[(0, 1, 2)]);
    let no_aldehyde = FragmentSpec {
        atoms: vec![FragmentAtom { hydrogens: vec![1], ..no_aldehyde.atoms[0].clone() }, no_aldehyde.atoms[1].clone()],
        ..no_aldehyde
    };
    let mut cases = vec![Problem { atoms: c6h10o(), hydrogens: Some(10), ..Problem::default() }];
    cases.push(Problem { fragments: vec![enone], ..cases[0].clone() });
    cases.push(Problem { fragments: vec![no_aldehyde], ..cases[0].clone() });
    let mut saturated = open("C6H12O");
    for (a, h) in saturated.atoms.iter_mut().zip([3, 2, 2, 2, 2, 0, 1]) {
        a.hydrogens = vec![h];
        a.hybrid = vec![3];
    }
    cases.push(Problem { forbidden_rings: vec![3, 4], ..saturated.clone() });
    cases.push(saturated);
    let mut sizes = Vec::new();
    for p in &cases {
        let ids = |r: SearchResult| {
            assert!(r.outcome.is_complete(), "{:?} {:?}", r.outcome, r.message);
            r.candidates.into_iter().map(|c| c.identity).collect::<Vec<_>>()
        };
        let from_formula = ids(run(&surge, p, LIMITS));
        assert_eq!(from_formula, ids(run(&Naive, p, LIMITS)));
        if let Some(lsd) = program("AILSA_DESK_LSD") {
            assert_eq!(from_formula, ids(run(&Lsd::new(&lsd), p, LIMITS)));
        }
        sizes.push(from_formula.len());
    }
    // Each restriction leaves something and takes something away.
    let [all, with_enone, no_aldehyde, no_small_ring, saturated] = sizes[..] else { panic!("{sizes:?}") };
    assert!(with_enone > 0 && with_enone < all && no_aldehyde > 0 && no_aldehyde < all, "{sizes:?}");
    assert!(no_small_ring > 0 && no_small_ring < saturated, "{sizes:?}");
}

#[test]
fn ring_options_remove_these_rings_and_nothing_else() {
    let Some(surge) = surge() else { return };
    let all = run(&surge, &open("C6H10O"), LIMITS).candidates;
    for size in 3..=7 {
        let result = run(&surge, &Problem { forbidden_rings: vec![size], ..open("C6H10O") }, LIMITS);
        let left: Vec<&String> = result.candidates.iter().map(|c| &c.identity).collect();
        let expected: Vec<&String> =
            all.iter().filter(|c| !c.assignments[0].has_ring_of(size)).map(|c| &c.identity).collect();
        assert_eq!(left, expected, "{size}");
        assert!(left.len() < all.len());
        // Up to six atoms Surge does it alone, beyond that the check has to.
        assert_eq!(result.removed.is_empty(), size <= 6, "{size}");
    }
}

#[test]
fn endings_are_told_apart() {
    let Some(surge) = surge() else { return };
    // C14H18O2 has far too many isomers to list.
    let large = round(1);
    let few = run(&surge, &large, Limits { solutions: 500, ..LIMITS });
    assert_eq!((few.outcome, few.combinations[0].solutions), (Outcome::SolutionLimit, 500));
    let started = Instant::now();
    let unlimited = Limits { solutions: u32::MAX, ..LIMITS };
    let late = run(&surge, &large, Limits { time: Duration::from_millis(400), ..unlimited });
    assert_eq!(late.outcome, Outcome::TimeLimit);
    assert!(started.elapsed() < Duration::from_secs(5));
    let cancel = Cancel::default();
    let folder = tempfile::tempdir().unwrap();
    let stopped = search_with(&surge, &large, folder.path(), unlimited, &cancel, &|p| {
        if p.solutions > 0 {
            cancel.cancel();
        }
    });
    assert_eq!(stopped.outcome, Outcome::Cancelled);
    // Exactly as many as allowed is complete.
    assert_eq!(run(&surge, &open("C4H10O"), Limits { solutions: 7, ..LIMITS }).outcome, Outcome::Solutions);
    assert_eq!(run(&surge, &open("C4H10O"), Limits { solutions: 6, ..LIMITS }).outcome, Outcome::SolutionLimit);

    let mut unknown = open("C2H6O");
    unknown.hydrogens = None;
    assert_eq!(run(&surge, &unknown, LIMITS).outcome, Outcome::Refused);
    let mut charged = open("C2H7N");
    charged.atoms[0].charge = 1;
    assert_eq!(run(&surge, &charged, LIMITS).outcome, Outcome::Refused);
    // Impossible parity.
    let odd = run(&surge, &open("C2H5"), LIMITS);
    assert_eq!(odd.outcome, Outcome::Refused, "{:?}", odd.message);
    assert_eq!(run(&Surge::new("no such program".as_ref()), &open("C2H6"), LIMITS).outcome, Outcome::NotRun);
}

#[test]
fn unusual_valences() {
    let Some(surge) = surge() else { return };
    // C2H6O2S with sulfur(VI): dimethyl sulfone is among the isomers.
    let mut p = open("C2H6O2S");
    p.atoms.iter_mut().filter(|a| a.element == "S").for_each(|a| a.valence = Some(6));
    let result = run(&surge, &p, LIMITS);
    assert_eq!(result.outcome, Outcome::Solutions, "{:?}", result.message);
    let sulfone = result.candidates.iter().map(|c| &c.assignments[0]).any(|s| {
        let near = s.neighbours();
        let at = s.nodes.iter().position(|n| n.element == "S").unwrap();
        let with = |element: &str, order| {
            near[at].iter().filter(|(i, o)| s.nodes[*i].element == element && *o == order).count()
        };
        with("O", 2) == 2 && with("C", 1) == 2
    });
    assert!(sulfone);
}
