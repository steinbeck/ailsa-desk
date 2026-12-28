//! Numbers of bonds that are open: S with 2, 4 or 6 bonds, N and P with 3 or 5. Checked against searches with settled numbers,
//! against an engine that tries everything, and against compounds that exist.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use case_engine::engine::Engine;
use case_engine::graph::{Node, Structure};
use case_engine::insight::{ConflictOptions, Lab, Verdict, assumptions, conflict, hypothesis};
use case_engine::lsd::Lsd;
use case_engine::problem::{AtomSet, AtomSpec, Count, Problem, RuleSpec, Statement};
use case_engine::search::{Cancel, Outcome, SearchResult, search_with};
use case_engine::surge::Surge;
use common::{LIMITS, Naive, atom, bond, program};
use std::collections::BTreeSet;
use std::path::Path;

fn open(element: &str, label: &str, others: &[u8]) -> AtomSpec {
    let most = if element == "N" { vec![0, 1, 2] } else { vec![0, 1] };
    AtomSpec { or_valences: others.to_vec(), ..atom(element, label, None, &most, &[2, 3]) }
}

fn oxygens(n: usize) -> Vec<AtomSpec> {
    (1..=n).map(|i| atom("O", &format!("O{i}"), None, &[0, 1], &[2, 3])).collect()
}

fn methyls(n: usize) -> Vec<AtomSpec> {
    (1..=n).map(|i| atom("C", &format!("C{i}"), Some(20.0 + i as f64), &[3], &[3])).collect()
}

fn problem(atoms: Vec<AtomSpec>, hydrogens: u32) -> Problem {
    Problem { atoms, hydrogens: Some(hydrogens), ..Problem::default() }
}

fn run(engine: &dyn Engine, problem: &Problem) -> SearchResult {
    let folder = tempfile::tempdir().unwrap();
    let result = search_with(engine, problem, folder.path(), LIMITS, &Cancel::default(), &|_| {});
    assert!(result.outcome.is_complete(), "{:?} {:?}", result.outcome, result.message);
    result
}

fn names(result: &SearchResult) -> BTreeSet<String> {
    result.candidates.iter().map(|c| c.identity.clone()).collect()
}

/// The structure with these atoms and bonds, `C3` for a methyl group.
fn structure(atoms: &[&str], bonds: &[(usize, usize, u8)]) -> Structure {
    let node = |a: &&str| {
        let element: String = a.chars().take_while(|c| !c.is_ascii_digit()).collect();
        let hydrogens = a[element.len()..].parse().unwrap_or(0);
        Node { element, hydrogens, charge: 0 }
    };
    Structure::new(atoms.iter().map(node).collect(), bonds.iter().map(|b| (b.0 - 1, b.1 - 1, b.2)), false)
}

/// Problem, how many answers there are to the open numbers of bonds, and a compound that has to be found.
fn compounds() -> Vec<(&'static str, Problem, usize, Structure)> {
    let with = |mut carbons: Vec<AtomSpec>, others: Vec<AtomSpec>| {
        carbons.extend(others);
        carbons
    };
    let s = |others: &[u8]| vec![open("S", "S1", others)];
    let n = || vec![open("N", "N1", &[5])];
    vec![
        (
            "dimethyl sulfone",
            problem(with(methyls(2), with(s(&[4, 6]), oxygens(2))), 6),
            3,
            structure(&["C3", "C3", "S", "O", "O"], &[(1, 3, 1), (2, 3, 1), (3, 4, 2), (3, 5, 2)]),
        ),
        (
            "dimethyl sulfoxide",
            problem(with(methyls(2), with(s(&[4, 6]), oxygens(1))), 6),
            // Without a second oxygen there is no sulfone.
            2,
            structure(&["C3", "C3", "S", "O"], &[(1, 3, 1), (2, 3, 1), (3, 4, 2)]),
        ),
        (
            "nitromethane",
            problem(with(methyls(1), with(n(), oxygens(2))), 3),
            2,
            structure(&["C3", "N", "O", "O"], &[(1, 2, 1), (2, 3, 2), (2, 4, 2)]),
        ),
        (
            "trimethylamine N-oxide",
            problem(with(methyls(3), with(n(), oxygens(1))), 9),
            2,
            structure(&["C3", "C3", "C3", "N", "O"], &[(1, 4, 1), (2, 4, 1), (3, 4, 1), (4, 5, 2)]),
        ),
        (
            "methanesulfonamide",
            problem(with(methyls(1), with(s(&[4, 6]), with(n(), oxygens(2)))), 5),
            // N(V) and S(IV) together would need both oxygens without hydrogen, and then two hydrogens are left over.
            4,
            structure(&["C3", "S", "N2", "O", "O"], &[(1, 2, 1), (2, 3, 1), (2, 4, 2), (2, 5, 2)]),
        ),
        (
            "trimethylphosphine oxide",
            problem(with(methyls(3), with(vec![open("P", "P1", &[5])], oxygens(1))), 9),
            2,
            structure(&["C3", "C3", "C3", "P", "O"], &[(1, 4, 1), (2, 4, 1), (3, 4, 1), (4, 5, 2)]),
        ),
    ]
}

/// The same problem with the numbers of bonds settled in every way, one search for each.
fn one_by_one(engine: &dyn Engine, problem: &Problem) -> BTreeSet<String> {
    let mut all = vec![problem.clone()];
    for i in 0..problem.atoms.len() {
        let others = problem.atoms[i].or_valences.clone();
        all = all
            .into_iter()
            .flat_map(|p| {
                let settled = |v: Option<u8>| {
                    let mut p = p.clone();
                    let a = &mut p.atoms[i];
                    (a.valence, a.or_valences) = (v, Vec::new());
                    if let Some(v) = v {
                        a.hybrid = vec![1, 2];
                        if a.element == "S" {
                            a.hybrid = vec![if v == 6 { 1 } else { 2 }];
                        }
                        if a.element == "P" {
                            a.hybrid = vec![2];
                        }
                        a.hydrogens = vec![0];
                    }
                    p
                };
                std::iter::once(None).chain(others.iter().copied().map(Some)).map(settled).collect::<Vec<_>>()
            })
            .collect();
    }
    all.iter().filter(|p| !p.combinations(1).list.is_empty()).flat_map(|p| names(&run(engine, p))).collect()
}

#[test]
fn an_open_number_of_bonds_finds_what_each_of_them_finds() {
    let Some(lsd) = program("AILSA_DESK_LSD") else { return };
    let lsd = Lsd::new(&lsd);
    for (name, p, readings, compound) in compounds() {
        let found = run(&lsd, &p);
        assert!(found.candidates.iter().any(|c| c.identity == compound.identity()), "{name} is missing");
        assert_eq!(names(&found), one_by_one(&lsd, &p), "{name}");
        assert_eq!(names(&found), names(&run(&Naive, &p)), "{name}: an engine that tries everything");
        let combinations = p.combinations(1000).list;
        let answers: BTreeSet<_> = combinations.iter().map(|c| c.valences.clone()).collect();
        assert_eq!(answers.len(), readings, "{name}: {answers:?}");
        // With the usual numbers alone the compound is not there: that is what went unsaid before.
        let mut usual = p.clone();
        usual.atoms.iter_mut().for_each(|a| a.or_valences.clear());
        assert!(!names(&run(&lsd, &usual)).contains(&compound.identity()), "{name}");
    }
}

#[test]
fn each_combination_names_the_number_of_bonds() {
    let (_, p, ..) = compounds().remove(0);
    let list = p.combinations(1000).list;
    let sulfone = list.iter().find(|c| c.valences[2] == Some(6)).unwrap();
    assert_eq!(sulfone.choices, ["S1: S(VI)", "O1: O sp2", "O2: O sp2"]);
    assert!(list.iter().any(|c| c.choices[0] == "S1: S(II)") && list.iter().any(|c| c.choices[0] == "S1: S(IV)"));
    // Nothing open, nothing said.
    assert!(problem(methyls(2), 6).combinations(10).list[0].valences.is_empty());
}

#[test]
fn atoms_nothing_tells_apart_are_not_exchanged() {
    let mut p = problem(methyls(4), 12);
    p.atoms.extend([open("N", "N1", &[5]), open("N", "N2", &[5])]);
    p.atoms.extend(oxygens(2));
    let answers =
        |p: &Problem| p.combinations(1000).list.into_iter().map(|c| c.valences).collect::<BTreeSet<_>>().len();
    // None, one, or both of them.
    assert_eq!(answers(&p), 3);
    p.bonds.push(bond(1, 5));
    assert_eq!(answers(&p), 4);
    // Equivalent ones are what the other is.
    p.atoms[4].class = Some(1);
    p.atoms[5].class = Some(1);
    assert_eq!(answers(&p), 2);
}

#[test]
fn double_bonds_of_a_group_lead_where_they_belong() {
    let Some(lsd) = program("AILSA_DESK_LSD") else { return };
    // C3H6OS: with S(IV) also CH3-S(=O)-CH=CH2, but not C=S(C)-O and the like.
    let mut p = problem(vec![atom("C", "C1", Some(40.0), &[3], &[3])], 6);
    p.atoms.push(atom("C", "C2", Some(140.0), &[1], &[2]));
    p.atoms.push(atom("C", "C3", Some(120.0), &[2], &[2]));
    p.atoms.push(AtomSpec { valence: Some(4), ..atom("S", "S1", None, &[0], &[2]) });
    p.atoms.push(atom("O", "O1", None, &[0], &[2]));
    let found = run(&Lsd::new(&lsd), &p);
    let sulfoxide = structure(&["C3", "C1", "C2", "S", "O"], &[(1, 4, 1), (2, 4, 1), (2, 3, 2), (4, 5, 2)]);
    assert_eq!(names(&found), BTreeSet::from([sulfoxide.identity()]));
    assert_eq!(names(&found), names(&run(&Naive, &p)));
}

#[test]
fn an_engine_without_atoms_gets_each_number_of_bonds() {
    let Some(surge) = program("AILSA_DESK_SURGE") else { return };
    let (_, p, _, sulfone) = compounds().remove(0);
    let found = run(&Surge::new(&surge), &p);
    assert_eq!(found.combinations.len(), 3);
    assert!(names(&found).contains(&sulfone.identity()));
}

#[test]
fn a_drawn_structure_settles_the_open_numbers() {
    let Some(lsd) = program("AILSA_DESK_LSD") else { return };
    let lsd = Lsd::new(&lsd);
    let folder = tempfile::tempdir().unwrap();
    let lab = Lab { engine: &lsd, folder: folder.path(), limits: LIMITS, cancel: &Cancel::default() };
    for (name, p, _, compound) in compounds() {
        let answer = hypothesis(&lab, &p, &compound).unwrap();
        assert_eq!((answer.verdict, answer.confirmed), (Verdict::Fits, Some(true)), "{name}: {answer:?}");
    }
    // Drawn with charges, as most programs do.
    let (_, p, ..) = compounds().remove(2);
    let mut nitro = structure(&["C3", "N", "O", "O"], &[(1, 2, 1), (2, 3, 2), (2, 4, 1)]);
    (nitro.nodes[1].charge, nitro.nodes[3].charge) = (1, -1);
    assert_eq!(hypothesis(&lab, &p, &nitro).unwrap().verdict, Verdict::Fits);
    // Something else is still something else.
    let ether = structure(&["C3", "N", "O", "O1"], &[(1, 3, 1), (2, 3, 1), (2, 4, 1)]);
    assert_eq!(hypothesis(&lab, &p, &ether).unwrap().verdict, Verdict::OtherAtoms);
}

/// Both methyl groups on S: with two bonds at S nothing is left for the oxygens.
#[test]
fn an_unquestioned_number_of_bonds_is_named_as_the_reason() {
    let (_, mut p, ..) = compounds().remove(0);
    p.atoms[2].or_valences.clear();
    p.bonds.extend([bond(1, 3), bond(2, 3)]);
    let folder = tempfile::tempdir().unwrap();
    let lab = Lab { engine: &Naive, folder: folder.path(), limits: LIMITS, cancel: &Cancel::default() };
    let sulfur = Statement::Valence { element: "S".into() };
    assert_eq!(sulfur.to_string(), "valence:S");
    let why = conflict(&lab, &p, &ConflictOptions::default(), &|_| {}).unwrap();
    assert!(why.singles.list.contains(&sulfur), "{why:?}");
    let (with, carried) = assumptions(&lab, &p, std::slice::from_ref(&sulfur), &|_| {}).unwrap();
    assert_eq!((with.outcome, carried[0].without.structures), (Outcome::NoSolution, 1));
    // Without a partner for a double bond nothing else is possible, and nothing is assumed.
    assert!(!problem(vec![atom("C", "C1", None, &[3], &[3]), open("S", "S1", &[])], 4).statements().contains(&sulfur));
}

/// LSD refuses to look for three neighbours of sulfur with two bonds. The rule alone is not to blame: a sulfoxide obeys it.
#[test]
fn a_contradiction_that_rests_on_the_usual_number_names_it() {
    let Some(lsd) = program("AILSA_DESK_LSD") else { return };
    let lsd = Lsd::new(&lsd);
    let mut atoms = methyls(2);
    atoms.extend([atom("S", "S1", None, &[0], &[3]), atom("O", "O1", None, &[0], &[2, 3])]);
    let neighbours = |n| {
        let of = AtomSet::Atoms(vec![0, 1, 3]);
        let rule = RuleSpec { id: "rule".into(), atoms: vec![2], count: Count::AtLeast, n, of };
        Problem { rules: vec![rule], ..problem(atoms.clone(), 6) }
    };
    let found = run(&lsd, &neighbours(3));
    assert_eq!((found.outcome, found.clash), (Outcome::NoSolution, vec!["valence:S".into(), "rule".into()]));
    // More neighbours than there are other atoms are too many for every number of bonds, and with an oxygen that has no
    // double bond there is no sulfoxide either.
    assert_eq!(run(&lsd, &neighbours(4)).clash, ["rule"]);
    let mut single = neighbours(3);
    single.atoms[3].hybrid = vec![3];
    assert_eq!(run(&lsd, &single).clash, ["rule"]);
}

/// The check would do, but LSD would list thousands of structures without a single S=O first.
#[test]
fn lsd_hears_what_the_double_bonds_of_a_group_lead_to() {
    let (_, p, ..) = compounds().remove(0);
    let lsd = Lsd::new(Path::new("lsd"));
    let mut said = Vec::new();
    for combination in p.combinations(24).list {
        let settled = p.with_valences(&combination.valences);
        let input = lsd.input(&settled, &combination.assignment, 10).unwrap();
        let about: Vec<String> = input.lines.into_iter().map(|l| l.text).filter(|t| t.starts_with("PROP")).collect();
        said.push((settled.atoms[2].valence, about));
    }
    said.dedup();
    let prop = |n: u8| vec![format!("PROP 3 {n} L1 +")];
    assert_eq!(said, [(None, vec![]), (Some(4), prop(1)), (Some(6), prop(2))]);
}

/// S-methyl-1,2-thiazine 1-oxide, a cyclic sulfoximine: S(=O)(=N) in a ring with two C=C. With all double bonds moved on by
/// one, S has one to carbon and none to nitrogen. LSD lists one of the two forms, and the numbers of the atoms decide which.
#[test]
fn a_ring_with_moving_double_bonds_is_not_lost() {
    let Some(lsd) = program("AILSA_DESK_LSD") else { return };
    let lsd = Lsd::new(&lsd);
    let ring = |sulfur: usize, step: usize| {
        // Around the ring: S, N, CH, CH, CH, CH, at the places from 1 to 6 where `sulfur` and `step` put them.
        let at = |k: usize| (sulfur + k * step) % 6;
        let mut atoms = vec![atom("C", "C", None, &[1], &[2]); 6];
        atoms[at(0)] = AtomSpec { valence: Some(6), hybrid: vec![1], ..atom("S", "S", None, &[0], &[1]) };
        atoms[at(1)] = atom("N", "N", None, &[0], &[2]);
        atoms.extend([atom("C", "Me", None, &[3], &[3]), atom("O", "O", None, &[0], &[2])]);
        let mut p = problem(atoms, 7);
        p.bonds = (0..6).map(|k| bond(at(k) + 1, at((k + 1) % 6) + 1)).collect();
        p.bonds.extend([bond(at(0) + 1, 7), bond(at(0) + 1, 8)]);
        (p, at(0), at(1))
    };
    for sulfur in 0..6 {
        for step in [1, 5] {
            let (p, s, n) = ring(sulfur, step);
            let found = run(&lsd, &p);
            assert_eq!(found.candidates.len(), 1, "S as atom {} and N as atom {}: {:?}", s + 1, n + 1, found.removed);
            // It is shown as what it is, not as an ylide.
            let shown = &found.candidates[0].assignments[0];
            assert!(shown.bonds.contains(&(s.min(n), s.max(n), 2)), "{:?}", shown.bonds);
        }
    }
}
