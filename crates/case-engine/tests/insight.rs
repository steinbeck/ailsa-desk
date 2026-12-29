//! Questions about the example solved by hand (nmrXiv S3041, C14H18O2, CC-BY-4.0, doi:10.57992/nmrxiv.p232.s3041).
//!
//! The expected numbers come from the evaluation by hand and from LSD 3.5.3 called directly. Needs LSD, see `example.rs`.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use case_engine::check::violation;
use case_engine::engine::{Abilities, End, Engine, Input, Task, Unable};
use case_engine::graph::Structure;
use case_engine::insight::{
    Answer, Conflict, ConflictOptions, Group, Lab, Obstacle, Reading, Verdict, assumptions, common as shared, compare,
    conflict, hypothesis, next_evidence, stability, support, what_if,
};
use case_engine::lsd::Lsd;
use case_engine::problem::{
    Assignment, AtomSet, AtomSpec, Count, FragmentAtom, FragmentSpec, LinkKind, LinkSpec, Problem, RuleSpec, Statement,
};
use case_engine::search::{Cancel, Candidate, Limits, Outcome, SearchResult, search_with};
use common::{LIMITS, Naive, atom, bond, cases, drawn, held, hmbc, is_right, link, program, round, with};
use proptest::prelude::*;
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::Duration;

struct Desk {
    engine: Lsd,
    folder: tempfile::TempDir,
    cancel: Cancel,
}

impl Desk {
    fn new() -> Option<Self> {
        let engine = Lsd::new(&program("AILSA_DESK_LSD")?);
        Some(Self { engine, folder: tempfile::tempdir().unwrap(), cancel: Cancel::default() })
    }

    fn lab(&self) -> Lab<'_> {
        Lab { engine: &self.engine, folder: self.folder.path(), limits: LIMITS, cancel: &self.cancel }
    }

    fn search(&self, problem: &Problem) -> SearchResult {
        let folder = tempfile::tempdir().unwrap();
        search_with(&self.engine, problem, folder.path(), LIMITS, &self.cancel, &|_| {})
    }

    fn conflict(&self, problem: &Problem, trusted: Vec<Statement>) -> Conflict {
        // More time than a person is made to wait: what is right is asked here, not how fast a shared computer is.
        let patient = Duration::from_secs(20);
        let options = ConflictOptions { trusted, each: patient, each_pair: patient, ..ConflictOptions::default() };
        conflict(&self.lab(), problem, &options, &|_| {}).unwrap()
    }
}

fn names(list: &[Statement]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

/// Right one first.
fn both(result: &SearchResult) -> [&Candidate; 2] {
    let [a, b] = &result.candidates[..] else { panic!("{} candidates", result.candidates.len()) };
    if is_right(&a.assignments[0]) { [a, b] } else { [b, a] }
}

#[test]
fn rounds_as_written_down() {
    let Some(desk) = Desk::new() else { return };
    for (number, assignments, structures) in [(1, 172, 45), (2, 36, 10), (3, 14, 4), (4, 4, 2), (6, 2, 2)] {
        let result = desk.search(&round(number));
        assert_eq!((result.assignments(), result.candidates.len()), (assignments, structures), "round {number}");
    }
}

#[test]
fn what_the_correlation_over_four_bonds_would_change() {
    let Some(desk) = Desk::new() else { return };
    // 0.93 / 163.11 in round 6: as an ordinary coupling 0, up to four bonds 1, not used 2.
    let p = with(round(6), held(&[(2, 13)]));
    let answers = what_if(&desk.lab(), &p, &["hmbc-2-13".into()], &[4, 5], &|_| {}).unwrap();
    let counts: Vec<(Reading, Outcome, usize)> =
        answers[0].readings.iter().map(|r| (r.reading, r.count.outcome, r.count.structures)).collect();
    assert_eq!(
        counts,
        [
            (Reading::Ordinary, Outcome::NoSolution, 0),
            (Reading::UpTo { bonds: 4 }, Outcome::Solutions, 1),
            (Reading::UpTo { bonds: 5 }, Outcome::Solutions, 2),
            (Reading::NotUsed, Outcome::Solutions, 2),
        ]
    );
    // The one structure is the right one.
    let result = desk.search(&p);
    assert_eq!(answers[0].readings[1].count.candidates, [both(&result)[0].identity.clone()]);
}

#[test]
fn what_if_agrees_with_separate_searches() {
    let Some(desk) = Desk::new() else { return };
    let p = with(round(3), held(&[(2, 13), (1, 5), (5, 10), (1, 10), (3, 10)]));
    let ids: Vec<String> = p.links.iter().map(|l| l.id.clone()).collect();
    let reported = Mutex::new(BTreeSet::new());
    let answers = what_if(&desk.lab(), &p, &ids, &[4], &|w| {
        reported.lock().unwrap().insert(w.link.clone());
    })
    .unwrap();
    assert_eq!(answers.iter().map(|w| w.link.clone()).collect::<Vec<_>>(), ids);
    assert_eq!(reported.into_inner().unwrap().len(), ids.len());
    for (i, answer) in answers.iter().enumerate() {
        for reading in &answer.readings {
            let mut alone = p.clone();
            (alone.links[i].used, alone.links[i].reach) = match reading.reading {
                Reading::Ordinary => (true, None),
                Reading::UpTo { bonds } if p.links[i].kind == LinkKind::Hmbc => (true, Some((2, bonds))),
                Reading::UpTo { bonds } => (true, Some((3, bonds))),
                Reading::NotUsed => (false, None),
            };
            let direct = desk.search(&alone);
            let counted = &reading.count;
            assert_eq!(
                (counted.outcome, counted.structures, counted.assignments),
                (direct.outcome, direct.candidates.len(), direct.assignments()),
                "{} {:?}",
                answer.link,
                reading.reading
            );
        }
    }
    // Nothing is left behind.
    assert_eq!(std::fs::read_dir(desk.folder.path()).unwrap().count(), 0);
}

#[test]
fn two_weak_peaks_that_exclude_each_other() {
    let Some(desk) = Desk::new() else { return };
    // Round 5c: either of the weak peaks 6.64 / 199.95 and 2.66 / 107.20 fits, both together do not. LSD called directly
    // with each line of the input left out in turn finds solutions in these two cases only.
    let p = with(round(4), hmbc(&[(1, 5), (5, 10)]));
    let found = desk.conflict(&p, Vec::new());
    assert_eq!(found.whole, Some(Answer::Nothing));
    assert_eq!(names(&found.singles.list), ["hmbc-1-5", "hmbc-5-10"]);
    assert!(found.singles.complete && found.complete && found.together.list.is_empty());
    let without = |g| found.groups.iter().find(|x| x.group == g).unwrap().without;
    assert_eq!(without(Group::Links), Answer::Fits);
    assert_eq!(without(Group::Bonds), Answer::Nothing);
    assert_eq!(without(Group::Everything), Answer::Fits);
    // Every atom and every pair of atoms takes one run; the questions about statements no more than there are statements.
    let decided = p.atoms.iter().filter(|a| a.hydrogens.len() == 1 || a.hybrid.len() == 1).count();
    assert!(found.atoms.complete);
    let runs = found.runs - decided - decided * (decided - 1) / 2;
    assert!(runs <= p.statements().len(), "{runs} runs");

    // The contradictory set is one: nothing fits it. And nothing in it is superfluous.
    let core = found.core.unwrap();
    assert!(core.irreducible && core.statements.len() < p.statements().len());
    let only =
        |keep: &[Statement]| p.statements().iter().filter(|s| !keep.contains(s)).fold(p.clone(), |p, s| p.without(s));
    assert_eq!(desk.search(&only(&core.statements)).outcome, Outcome::NoSolution);

    // With all else taken for granted the answer is just these two.
    let trusted =
        p.statements().into_iter().filter(|s| !["hmbc-1-5", "hmbc-5-10"].contains(&&*s.to_string())).collect();
    let found = desk.conflict(&p, trusted);
    assert_eq!(names(&found.core.unwrap().statements), ["hmbc-1-5", "hmbc-5-10"]);
}

#[test]
fn a_methyl_group_with_five_partners() {
    let Some(desk) = Desk::new() else { return };
    let p = with(round(3), hmbc(&[(2, 13)]));
    let found = desk.conflict(&p, Vec::new());
    assert_eq!(names(&found.singles.list), ["hmbc-2-13"]);
    let expected = Obstacle::TooManyPartners {
        atom: 12,
        kind: LinkKind::Hmbc,
        most: 4,
        partners: vec![1, 5, 6, 7, 9],
        links: hmbc(&[(6, 13), (7, 13), (8, 13), (10, 13), (2, 13)]).into_iter().map(|l| l.id).collect(),
    };
    assert_eq!(found.obstacles, [expected]);
    // In round 1 the peak at 29.43 is as good a suspect: too little is known yet.
    let early = desk.conflict(&with(round(1), hmbc(&[(2, 13)])), Vec::new());
    assert_eq!(names(&early.singles.list), ["hmbc-10-13", "hmbc-2-13"]);
}

#[test]
fn three_wrong_peaks_at_once() {
    let Some(desk) = Desk::new() else { return };
    // Two couplings over four bonds and a satellite, all taken for ordinary ones.
    let found = desk.conflict(&with(round(6), hmbc(&[(1, 10), (2, 13), (12, 14)])), Vec::new());
    assert!(found.singles.list.is_empty() && found.singles.complete);
    let sets: Vec<Vec<String>> = found.together.list.iter().map(|s| names(s)).collect();
    assert!(sets.contains(&["hmbc-1-10", "hmbc-2-13", "hmbc-12-14"].map(String::from).to_vec()), "{sets:?}");
    // Sets of three that include bonds were not tried, and the answer says so.
    assert!(!found.together.complete && !found.complete);
}

/// With a hydrogen left open elsewhere the balance agrees after one change alone. Every pair with this atom finds it.
#[test]
fn one_change_that_is_enough_is_named_once() {
    let Some(desk) = Desk::new() else { return };
    let found = desk.conflict(&one_atom_wrong(), Vec::new());
    assert_eq!(found.whole, Some(Answer::Nothing));
    let changes: Vec<Vec<(usize, u8)>> =
        found.atoms.list.iter().map(|l| l.iter().map(|c| (c.atom, c.hydrogens)).collect()).collect();
    assert_eq!(changes[0], [(7, 1)], "{changes:?}");
    for (i, one) in changes.iter().enumerate() {
        assert!(!changes[..i].contains(one), "twice: {changes:?}");
        assert!(i == 0 || !one.contains(&(7, 1)), "more than needed: {changes:?}");
    }
}

/// The example with CH 8 taken for a carbon without hydrogen, and an oxygen that may carry the one left over.
fn one_atom_wrong() -> Problem {
    let mut p = round(6);
    p.atoms[7].hydrogens = vec![0];
    p.atoms[15].hydrogens = vec![0, 1];
    p
}

/// LSD, but its time is up as soon as two atoms are open: what a busy computer does to a larger molecule.
struct Hurried(Lsd);

impl Engine for Hurried {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn abilities(&self) -> Abilities {
        self.0.abilities()
    }
    fn unavailable(&self) -> Option<String> {
        self.0.unavailable()
    }
    fn input(&self, problem: &Problem, assignment: &Assignment, most: u32) -> Result<Input, Unable> {
        self.0.input(problem, assignment, most)
    }
    fn blamed(&self, problem: &Problem, words: &str) -> Vec<Statement> {
        self.0.blamed(problem, words)
    }
    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End {
        let open = task.problem.atoms.iter().filter(|a| a.hydrogens.len() > 2).count();
        if open > 1 { End::TimeLimit } else { self.0.run(task, take) }
    }
}

#[test]
fn one_change_that_is_enough_is_found_without_time_for_pairs() {
    let Some(desk) = Desk::new() else { return };
    let engine = Hurried(Lsd::new(&program("AILSA_DESK_LSD").unwrap()));
    let lab = Lab { engine: &engine, ..desk.lab() };
    let found = conflict(&lab, &one_atom_wrong(), &ConflictOptions::default(), &|_| {}).unwrap();
    assert_eq!(found.whole, Some(Answer::Nothing));
    let changes: Vec<Vec<(usize, u8)>> =
        found.atoms.list.iter().map(|l| l.iter().map(|c| (c.atom, c.hydrogens)).collect()).collect();
    assert_eq!(changes, [[(7, 1)]]);
    assert!(!found.atoms.complete, "no pair was answered");
}

/// However short the time is: either the change is named, or it is said that not everything was tried.
#[test]
fn a_deadline_that_is_too_short_is_admitted() {
    let Some(desk) = Desk::new() else { return };
    for time in [1, 20, 60, 150, 400, 1000] {
        let lab = Lab { limits: Limits { time: Duration::from_millis(time), ..LIMITS }, ..desk.lab() };
        let found = conflict(&lab, &one_atom_wrong(), &ConflictOptions::default(), &|_| {}).unwrap();
        let named = found.atoms.list.iter().any(|l| l.len() == 1 && l[0].atom == 7);
        assert!(named || !found.atoms.complete, "{time} ms: {:?} {:?}", found.whole, found.atoms);
    }
}

#[test]
fn two_hydrogen_counts_exchanged_are_found_although_every_correlation_is_true() {
    let Some(desk) = Desk::new() else { return };
    // CH 8 and CH2 9 taken for each other; the balance still agrees. Then the same with the sp2 carbon 5 and the CH 8.
    let mut hydrogens = round(6);
    (hydrogens.atoms[7].hydrogens, hydrogens.atoms[8].hydrogens) = (vec![2], vec![1]);
    let mut hybrid = round(6);
    (hybrid.atoms[4].hybrid, hybrid.atoms[7].hybrid) = (vec![3], vec![2]);
    for (p, right) in [(hydrogens, [(7, 1, 3), (8, 2, 3)]), (hybrid, [(4, 1, 2), (7, 1, 3)])] {
        let found = desk.conflict(&p, Vec::new());
        assert_eq!(found.whole, Some(Answer::Nothing));
        let pairs: Vec<Vec<(usize, u8, u8)>> = found
            .atoms
            .list
            .iter()
            .map(|pair| pair.iter().map(|c| (c.atom, c.hydrogens, c.hybrid)).collect())
            .collect();
        assert!(pairs.contains(&right.to_vec()), "{pairs:?}");
        assert!(found.atoms.complete);
    }
    // Where the atoms are right and a correlation is wrong, that correlation is still named.
    let p = with(round(6), vec![link(LinkKind::Hmbc, 14, 5)]);
    let found = desk.conflict(&p, Vec::new());
    assert!(names(&found.singles.list).contains(&"hmbc-14-5".to_owned()));
}

#[test]
fn no_conflict_where_something_fits() {
    let Some(desk) = Desk::new() else { return };
    let found = desk.conflict(&round(6), Vec::new());
    assert_eq!((found.whole, found.runs, found.complete), (Some(Answer::Fits), 1, true));
}

#[test]
fn a_contradiction_lsd_finds_while_reading() {
    let Some(desk) = Desk::new() else { return };
    // The methyl group 14 is coupled with CH 8 and cannot have a second neighbour: LSD stops with "error 283".
    let p = with(round(6), vec![link(LinkKind::Cosy, 14, 10)]);
    let result = desk.search(&p);
    assert_eq!(result.outcome, Outcome::NoSolution);
    assert!(result.message.unwrap().contains("283"));
    let found = desk.conflict(&p, Vec::new());
    assert_eq!(found.whole, Some(Answer::Nothing));
    assert!(names(&found.singles.list).contains(&"cosy-14-10".to_owned()));
    // The same bond stated twice is no contradiction.
    let mut twice = round(6);
    twice.bonds.push(bond(16, 3));
    twice.bonds[3].id = "again".into();
    assert_eq!(desk.search(&twice).candidates.len(), 2);
}

#[test]
fn a_part_that_contradicts_itself_has_no_solution_and_refuses_nothing() {
    let Some(desk) = Desk::new() else { return };
    // The neighbours 8 and 11 are known as a bond, too. The part in which their COSY correlation is the long one cannot be:
    // LSD answers "error 259". A limit just too small for everything at once makes the search fall into its parts.
    let mut p = round(3);
    p.bonds.push(bond(8, 11));
    p.long_range = 1;
    let whole = desk.search(&p);
    assert_eq!(whole.outcome, Outcome::Solutions);
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits { solutions: whole.combinations[0].solutions - 1, ..LIMITS };
    let parts = search_with(&desk.engine, &p, folder.path(), limits, &desk.cancel, &|_| {});
    assert_eq!(parts.outcome, Outcome::Solutions, "{:?}", parts.message);
    assert!(parts.combinations[0].exact_runs > 1);
    assert_eq!(all_of(&parts), all_of(&whole));
}

#[test]
fn two_entries_that_exclude_each_other_are_named() {
    let Some(desk) = Desk::new() else { return };
    let far = |a, b| LinkSpec { reach: Some((4, 4)), ..link(LinkKind::Hmbc, a, b) };
    // Bonded, or two bonds apart, and four bonds from the proton at the same time.
    let near = LinkSpec { reach: Some((3, 3)), ..link(LinkKind::Hmbc, 8, 11) };
    for (p, pair) in [
        (with(round(4), vec![far(16, 3)]), vec!["bond-3-16", "hmbc-16-3"]),
        // A second correlation of the same atoms has no part in it.
        (with(round(2), vec![near, link(LinkKind::Hmbc, 11, 8)]), vec!["cosy-11-8", "hmbc-8-11"]),
    ] {
        let found = desk.search(&p);
        assert_eq!(found.outcome, Outcome::NoSolution, "{:?}", found.message);
        assert_eq!(found.clash, pair);
    }
    // Three neighbours for an atom with room for one: no pair is to blame, so none is named.
    let p = with(round(6), vec![link(LinkKind::Cosy, 14, 10)]);
    assert!(desk.search(&p).clash.is_empty());
}

#[test]
fn long_correlations_in_steps() {
    let Some(desk) = Desk::new() else { return };
    // LSD called directly, each COSY correlation with `3 4` and ELIM 1 or 2, and the long correlations in its solutions
    // counted by an independent script: 36 assignments without a long one, 232 with one, 1118 with two.
    let order = Mutex::new(Vec::new());
    let stages = stability(&desk.lab(), &round(2), 2, 4, &|s| order.lock().unwrap().push(s.allowed)).unwrap();
    assert_eq!(order.into_inner().unwrap(), [0, 1, 2]);
    let counts: Vec<(usize, usize)> = stages.iter().map(|s| (s.result.assignments(), s.added.len())).collect();
    assert_eq!(counts, [(36, 10), (36 + 232, 55), (36 + 232 + 1118, 241)]);
    assert!(stages.iter().all(|s| s.result.outcome == Outcome::Solutions && s.not_reached.is_empty()));
    assert_eq!(stages[2].result.candidates.len(), 10 + 55 + 241);
    for stage in &stages {
        for added in &stage.added {
            assert_eq!(added.long[0].len(), usize::from(stage.allowed), "{added:?}");
        }
    }
    // In round 6 LSD lists 15, but in nine of them more than two are long: LSD counts 30.73 / 1.08 and 19.70 / 1.45 once,
    // because they join the same two carbons, and COSY not at all. The check takes them out.
    let stages = stability(&desk.lab(), &round(6), 2, 4, &|_| {}).unwrap();
    assert_eq!(stages[2].result.combinations[0].solutions, 15);
    assert_eq!(stages[2].result.assignments(), 6);
}

#[test]
fn a_stage_cut_short_says_so() {
    let Some(desk) = Desk::new() else { return };
    let mut lab = desk.lab();
    lab.limits.solutions = 60;
    let stages = stability(&lab, &round(2), 1, 4, &|_| {}).unwrap();
    assert_eq!(stages[0].result.outcome, Outcome::Solutions);
    assert_eq!(stages[1].result.outcome, Outcome::SolutionLimit);
    // What was found before and not here is named, so that nobody takes it for excluded.
    let here: BTreeSet<&String> = stages[1].result.candidates.iter().map(|c| &c.identity).collect();
    let missing = stages[0].result.candidates.iter().filter(|c| !here.contains(&c.identity)).count();
    assert_eq!(stages[1].not_reached.len(), missing);
}

#[test]
fn what_the_carbonyl_carries() {
    let Some(desk) = Desk::new() else { return };
    // "199.95 ppm is the C=O": 10 structures with it, 45 without.
    let p = round(2);
    let mut asked = vec![Statement::Bond { id: "bond-1-15".into() }];
    asked.extend(p.decisions());
    let (with, carried) = assumptions(&desk.lab(), &p, &asked, &|_| {}).unwrap();
    assert_eq!((with.structures, carried[0].without.structures, carried[0].more), (10, 45, 35));
    assert!(carried.iter().all(|c| c.complete), "{carried:#?}");
    // One hydrogen count alone cannot be different: the formula has 18.
    assert!(carried.iter().filter(|c| matches!(c.statement, Statement::Hydrogens { .. })).all(|c| c.forced));
}

/// Bonds between carbon and proton in the solution, from the table of correlations written down by hand.
const BY_HAND: [(usize, usize, u8); 45] = [
    (1, 12, 3),
    (6, 12, 2),
    (7, 12, 3),
    (9, 12, 3),
    (6, 13, 3),
    (7, 13, 2),
    (8, 13, 3),
    (10, 13, 3),
    (2, 13, 4),
    (7, 14, 3),
    (8, 14, 2),
    (11, 14, 3),
    (2, 3, 3),
    (4, 3, 3),
    (5, 3, 2),
    (2, 5, 3),
    (4, 5, 2),
    (3, 5, 2),
    (1, 5, 3),
    (1, 9, 3),
    (6, 9, 2),
    (8, 9, 3),
    (11, 9, 2),
    (12, 9, 3),
    (2, 10, 2),
    (4, 10, 3),
    (6, 10, 3),
    (7, 10, 2),
    (8, 10, 3),
    (5, 10, 4),
    (1, 10, 4),
    (13, 10, 3),
    (3, 10, 4),
    (6, 11, 3),
    (8, 11, 2),
    (9, 11, 2),
    (14, 11, 3),
    (7, 11, 3),
    (14, 13, 4),
    (12, 13, 4),
    (5, 4, 0),
    (5, 6, 0),
    (1, 15, 0),
    (1, 16, 0),
    (1, 1, 0),
];

#[test]
fn what_separates_the_last_two() {
    let Some(desk) = Desk::new() else { return };
    let pairs: Vec<(usize, usize)> = BY_HAND.iter().map(|(a, b, _)| (*a, *b)).collect();
    let links = held(&pairs);
    let result = desk.search(&round(6));
    let table = compare(&round(6), &links, &both(&result));
    for (a, b, bonds) in BY_HAND {
        let row = table.links.iter().find(|r| r.id == format!("hmbc-{a}-{b}")).unwrap();
        // The last five name atoms without a proton: no coupling, no number.
        assert_eq!(row.bonds[0], (bonds > 0).then_some(bonds), "{}", row.id);
    }
    // The two weak peaks come first, then the strong one over four bonds that decided the case: four bonds here, five there.
    let first: Vec<&str> = table.links[..3].iter().map(|r| r.id.as_str()).collect();
    assert_eq!(first, ["hmbc-1-5", "hmbc-5-10", "hmbc-2-13"]);
    assert_eq!(table.links[2].bonds, [Some(4), Some(5)]);
    assert!(table.links[5..].iter().all(|r| !r.differs));
    // The C=O and the CH2 change places at the furan ring.
    let bonds: Vec<(usize, usize)> = table.bonds.iter().map(|b| (b.a + 1, b.b + 1)).collect();
    assert_eq!(bonds, [(1, 2), (1, 4), (2, 10), (4, 10)]);
}

#[test]
fn comparison_shows_each_candidate_in_its_best_light() {
    let Some(desk) = Desk::new() else { return };
    // Round 1 leaves many ways to assign the signals to the same structure. The weak peaks and the long one are held back.
    let p = round(1);
    let result = desk.search(&p);
    let extra = held(&[(1, 5), (5, 10), (2, 13), (3, 10), (2, 3)]);
    let many: Vec<&Candidate> = result.candidates.iter().filter(|c| c.assignments.len() > 1).collect();
    let table = compare(&p, &extra, &many);
    let satisfied = |s: &Structure| {
        let each = extra.iter().filter(|l| {
            let mut used = (*l).clone();
            used.used = true;
            violation(&Problem { links: vec![used], ..Problem::default() }, s).is_none()
        });
        each.count()
    };
    for (c, candidate) in many.iter().enumerate() {
        let shown = satisfied(&candidate.assignments[table.shown[c]]);
        assert_eq!(shown, candidate.assignments.iter().map(satisfied).max().unwrap());
        assert_eq!(shown, table.links.iter().filter(|r| r.within[c]).count());
    }
    let differ = |c: &&&Candidate| c.assignments.iter().map(satisfied).collect::<BTreeSet<_>>().len() > 1;
    assert!(many.iter().any(|c| differ(&c)), "all assignments are equally good: a weak test");
    for row in &table.links {
        for (bonds, range) in row.bonds.iter().zip(&row.range) {
            let (Some(b), Some((least, most))) = (bonds, range) else { continue };
            assert!(least <= b && b <= most);
        }
    }
}

#[test]
fn what_45_candidates_share() {
    let Some(desk) = Desk::new() else { return };
    let p = round(1);
    let result = desk.search(&p);
    let found = shared(&p, &result.candidates, 1.0);
    assert_eq!((found.candidates, found.assignments), (45, 172));
    // "The cyclopentane part is the same everywhere": five-membered ring 6-7-8-11-9 with its three methyl groups.
    let settled: BTreeSet<(usize, usize)> =
        found.bonds.iter().filter(|b| b.always == 45).map(|b| (b.a + 1, b.b + 1)).collect();
    for ring in [(6, 7), (7, 8), (8, 11), (9, 11), (6, 9), (6, 12), (7, 13), (8, 14)] {
        assert!(settled.contains(&ring), "{ring:?}");
    }
    // Every number recounted in the plainest way.
    for b in &shared(&p, &result.candidates, 0.0).bonds {
        let has = |s: &&Structure| s.bonds.iter().any(|x| (x.0, x.1) == (b.a, b.b));
        let shares = result.candidates.iter().map(|c| (c.assignments.iter().filter(has).count(), c.assignments.len()));
        let (mut always, mut sometimes) = (0, 0);
        for (with, all) in shares {
            always += usize::from(with == all);
            sometimes += usize::from(with > 0 && with < all);
        }
        assert_eq!((b.always, b.sometimes), (always, sometimes), "{b:?}");
    }
    assert!(shared(&p, &result.candidates, 0.8).bonds.iter().any(|b| b.sometimes > 0));
    // Open are the sp2 carbons, the C=O, one CH2 and the oxygens.
    let open: BTreeSet<usize> = found.changeable.iter().map(|c| c.atom + 1).collect();
    assert_eq!(open, BTreeSet::from([1, 2, 3, 4, 5, 10, 15, 16]));
    assert_eq!(found.rings.iter().map(|r| r.candidates).sum::<usize>(), 45);
    assert!(
        found.rings.iter().all(|r| r.rings.len() == 3),
        "C14H18O2 has six unsaturations, three of them double bonds"
    );
}

#[test]
fn which_correlation_would_decide() {
    let Some(desk) = Desk::new() else { return };
    let p = with(round(6), held(&[(1, 5), (5, 10)]));
    let result = desk.search(&p);
    let list = next_evidence(&p, &result.candidates, 10);
    let pairs: Vec<(usize, usize, &[String])> = list.iter().map(|e| (e.a + 1, e.b + 1, &e.held[..])).collect();
    let held = ["hmbc-1-5".to_owned(), "hmbc-5-10".to_owned()];
    assert_eq!(pairs, [(1, 5, &held[..1]), (5, 10, &held[1..]), (10, 5, &[][..])]);
    // Each number is what a search with that correlation would leave.
    let p = round(2);
    let result = desk.search(&p);
    for e in next_evidence(&p, &result.candidates, 8) {
        let kind = e.kind;
        let left = desk.search(&with(p.clone(), vec![link(kind, e.a + 1, e.b + 1)])).candidates.len();
        assert_eq!((e.always + e.sometimes, e.never), (left, result.candidates.len() - left), "{e:?}");
    }
}

#[test]
fn what_no_measurement_supports() {
    let Some(desk) = Desk::new() else { return };
    let p = with(round(6), held(&[(1, 5), (13, 10)]));
    let result = desk.search(&p);
    let right = &both(&result)[0].assignments[0];
    let found = support(&p, right);
    // The oxygen of the C=O, its bond (an assumption) and the bond that decides between the two candidates.
    assert_eq!(found.unsupported_atoms().map(|a| a.atom + 1).collect::<Vec<_>>(), [15]);
    let bonds: Vec<(usize, usize, &[String])> =
        found.unsupported_bonds().map(|b| (b.a + 1, b.b + 1, &b.assumed[..])).collect();
    assert_eq!(bonds, [(1, 4, &[][..]), (1, 15, &["bond-1-15".to_owned()][..])]);
    let both_bonds = found.bonds.iter().find(|b| (b.a + 1, b.b + 1) == (7, 13)).unwrap();
    assert!(["hmbc-7-13", "hmbc-6-13"].iter().all(|id| both_bonds.links.iter().any(|l| l == id)));
    // Two expected couplings were noted and held back, others never.
    let held: Vec<(usize, usize)> =
        found.not_seen.iter().filter(|e| !e.held.is_empty()).map(|e| (e.a + 1, e.b + 1)).collect();
    assert_eq!(held, [(1, 5), (13, 10)]);
    assert!(found.not_seen.iter().any(|e| (e.a + 1, e.b + 1, e.bonds) == (7, 8, 2) && e.held.is_empty()));
}

#[test]
fn a_drawn_structure_is_looked_for() {
    let Some(desk) = Desk::new() else { return };
    let result = desk.search(&round(6));
    let [right, wrong] = both(&result).map(|c| drawn(&c.assignments[0], 5));
    // Both are solutions of round 6.
    for (structure, candidate) in [&right, &wrong].into_iter().zip(both(&result)) {
        let found = hypothesis(&desk.lab(), &round(6), structure).unwrap();
        assert_eq!((found.verdict, found.confirmed, found.complete), (Verdict::Fits, Some(true), true));
        assert_eq!(found.assignments, candidate.assignments);
    }
    // The misleading weak peak 2.66 / 107.20 leaves the wrong one only, and it alone excludes the right one.
    for (pair, excluded, other) in [((5, 10), &right, &wrong), ((1, 5), &wrong, &right)] {
        let p = with(round(6), hmbc(&[pair]));
        assert_eq!(hypothesis(&desk.lab(), &p, other).unwrap().verdict, Verdict::Fits);
        let found = hypothesis(&desk.lab(), &p, excluded).unwrap();
        assert_eq!((found.verdict, found.at_least, found.complete), (Verdict::Excluded, 1, true));
        let [objection] = &found.objections[..] else { panic!("{found:?}") };
        let [against] = &objection.against[..] else { panic!("{found:?}") };
        assert_eq!(against.statement, Statement::Link { id: format!("hmbc-{}-{}", pair.0, pair.1) });
        assert_eq!((against.bonds, against.reach), (Some(4), Some((2, 3))));
    }
}

#[test]
fn drawn_structures_fit_exactly_if_the_search_finds_them() {
    let Some(desk) = Desk::new() else { return };
    // The 45 structures of round 1 against the later rounds.
    let first = desk.search(&round(1));
    for number in [1, 2, 3, 4, 6] {
        let p = round(number);
        let left = desk.search(&p);
        for (i, candidate) in first.candidates.iter().enumerate().skip(usize::from(number) % 3).step_by(3) {
            let found = hypothesis(&desk.lab(), &p, &drawn(&candidate.assignments[0], i)).unwrap();
            let listed = left.candidates.iter().find(|c| c.identity == candidate.identity);
            assert_eq!(found.verdict == Verdict::Fits, listed.is_some(), "round {number}, structure {i}: {found:?}");
            assert!(found.complete);
            // Leaving out what is named makes it a solution.
            for objection in found.objections.iter().take(1) {
                let less = objection.against.iter().fold(p.clone(), |p, a| p.without(&a.statement));
                let free = hypothesis(&desk.lab(), &less, &drawn(&candidate.assignments[0], i + 3)).unwrap();
                assert_eq!((free.verdict, free.confirmed), (Verdict::Fits, Some(true)));
            }
        }
    }
}

#[test]
fn only_the_engine_knows_bredts_rule() {
    let Some(desk) = Desk::new() else { return };
    // C7H10 with two rings and one double bond, no correlations.
    let mut p = Problem { hydrogens: Some(10), ..Problem::default() };
    for (h, y) in [(1, 2), (0, 2), (1, 3), (2, 3), (2, 3), (2, 3), (2, 3)] {
        let label = format!("C{}", p.atoms.len() + 1);
        p.atoms.push(atom("C", &label, Some(f64::from(u8::try_from(p.atoms.len()).unwrap())), &[h], &[y]));
    }
    let strict = Problem { bredt: true, ..p.clone() };
    let (all, allowed) = (desk.search(&p), desk.search(&strict));
    let refused = all.candidates.iter().find(|c| allowed.candidates.iter().all(|a| a.identity != c.identity)).unwrap();
    let found = hypothesis(&desk.lab(), &strict, &drawn(&refused.assignments[0], 2)).unwrap();
    assert_eq!((found.verdict, found.confirmed), (Verdict::Excluded, Some(true)));
    assert_eq!(found.objections[0].against[0].statement, Statement::Bredt);
    let found = hypothesis(&desk.lab(), &strict, &drawn(&allowed.candidates[0].assignments[0], 2)).unwrap();
    assert_eq!((found.verdict, found.confirmed), (Verdict::Fits, Some(true)));
}

#[test]
fn support_follows_the_shortest_ways() {
    let Some(desk) = Desk::new() else { return };
    // All ways between the ends of each correlation, tried one by one.
    fn ways(s: &Structure, path: &mut Vec<usize>, to: usize, left: u8, found: &mut BTreeSet<(usize, usize)>) {
        let at = *path.last().unwrap();
        if at == to && left == 0 {
            found.extend(path.windows(2).map(|w| (w[0].min(w[1]), w[0].max(w[1]))));
        }
        if left > 0 {
            for &(next, _) in &s.neighbours()[at] {
                if !path.contains(&next) {
                    path.push(next);
                    ways(s, path, to, left - 1, found);
                    path.pop();
                }
            }
        }
    }
    for p in [round(2), round(6)] {
        for s in desk.search(&p).candidates.iter().flat_map(|c| &c.assignments) {
            let found = support(&p, s);
            let distances = s.distances();
            for link in &p.links {
                let (a, b) = (link.a[0], link.b[0]);
                let mut expected = BTreeSet::new();
                ways(s, &mut vec![a], b, distances.between(a, b), &mut expected);
                let bonds = found.bonds.iter().filter(|x| x.links.contains(&link.id)).map(|x| (x.a, x.b));
                assert_eq!(bonds.collect::<BTreeSet<_>>(), expected, "{}", link.id);
                let inner: BTreeSet<usize> =
                    expected.iter().flat_map(|(x, y)| [*x, *y]).filter(|i| *i != a && *i != b).collect();
                let atoms = found.atoms.iter().filter(|x| x.inside.contains(&link.id)).map(|x| x.atom);
                assert_eq!(atoms.collect::<BTreeSet<_>>(), inner, "{}", link.id);
            }
        }
    }
}

type Skeleton = (Vec<u8>, Vec<(usize, usize)>);

/// Everything a search found, assignments one by one: hydrogens and the pairs of atoms with a bond. Of several places for
/// the double bonds LSD lists one.
fn all_of(result: &SearchResult) -> BTreeSet<Skeleton> {
    let each = result.candidates.iter().flat_map(|c| &c.assignments);
    each.map(|s| (s.nodes.iter().map(|n| n.hydrogens).collect(), s.bonds.iter().map(|b| (b.0, b.1)).collect()))
        .collect()
}

#[test]
fn a_weaker_statement_with_the_check_equals_the_exact_searches_together() {
    let Some(desk) = Desk::new() else { return };
    let list = |id: &str, kind, a: &[usize], b: &[usize]| {
        let minus = |side: &[usize]| side.iter().map(|i| i - 1).collect();
        LinkSpec { id: id.into(), a: minus(a), b: minus(b), ..link(kind, 1, 2) }
    };
    let far = |mut l: LinkSpec, to| {
        l.reach = Some((l.kind.usual_reach().0, to));
        l
    };
    let one = with(round(2), vec![list("2.66", LinkKind::Hmbc, &[2], &[9, 10])]);
    let two = with(
        one.clone(),
        vec![list("1.8", LinkKind::Hmbc, &[7], &[8, 11]), list("c", LinkKind::Cosy, &[8, 9], &[11, 14])],
    );
    let wide = with(round(2), vec![list("five", LinkKind::Hmbc, &[1, 3, 5, 12, 14], &[10])]);
    let tolerant = Problem { long_range: 1, ..round(3) };
    let both = with(tolerant.clone(), vec![far(link(LinkKind::Hmbc, 2, 13), 4)]);
    for (name, p, parts) in [
        ("one", one, 2),
        ("two", two, 8),
        ("wide", wide, 2),
        // No exception, or one of 4 COSY and 31 HMBC correlations. One with a reach of its own is no exception.
        ("tolerance", tolerant, 36),
        ("tolerance and far", both, 36),
    ] {
        let whole = desk.search(&p);
        assert_eq!((whole.outcome, whole.combinations[0].exact_runs), (Outcome::Solutions, 0), "{name}");
        assert!(!whole.removed.is_empty(), "{name}: the statement was not weaker");
        let exact = desk.engine.split(&p, &p.combinations(1).list[0].assignment).unwrap();
        assert_eq!(exact.len(), parts, "{name}");
        let mut union = BTreeSet::new();
        for part in &exact {
            let found = desk.search(part);
            assert!(found.outcome.is_complete());
            union.extend(all_of(&found));
        }
        assert_eq!(all_of(&whole), union, "{name}");

        // A limit the weaker statement exceeds and the exact ones keep: the search changes over by itself.
        let engine_found = whole.combinations[0].solutions;
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits { solutions: engine_found - 1, ..LIMITS };
        let limited = search_with(&desk.engine, &p, folder.path(), limits, &desk.cancel, &|_| {});
        assert_eq!(
            (limited.outcome, limited.combinations[0].exact_runs),
            (Outcome::Solutions, u32::try_from(parts).unwrap())
        );
        assert_eq!(all_of(&limited), union, "{name}");
        // A limit even they exceed: incomplete, and said so. What was found is kept.
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits { solutions: 2, ..LIMITS };
        let short = search_with(&desk.engine, &p, folder.path(), limits, &desk.cancel, &|_| {});
        assert_eq!(short.outcome, Outcome::SolutionLimit, "{name}");
        assert!(all_of(&short).is_subset(&union) && short.assignments() > 0);
    }
}

#[test]
fn one_long_correlation_is_told_exactly() {
    let Some(desk) = Desk::new() else { return };
    // LSD itself returned 3, 2 and 2 structures for these, because it spent the exception on another correlation. With the
    // usual reach stated for all others nothing is left to remove.
    for pair in [(2, 13), (5, 10), (1, 10), (1, 5)] {
        let mut p = with(round(6), hmbc(&[pair]));
        p.links.last_mut().unwrap().reach = Some((2, 4));
        let found = desk.search(&p);
        assert!(found.removed.is_empty() && found.combinations[0].input.weakened.is_empty(), "{pair:?}");
        assert_eq!(found.assignments(), if pair == (2, 13) { 1 } else { 2 });
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(300), failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn lsd_and_trying_everything_agree_on_random_problems(
        links in prop::collection::vec(any_link(), 1..8),
        bonds in prop::collection::vec((0usize..7, 0usize..7), 0..4),
        rule in prop::option::weighted(0.3, any_rule()),
        fragment in prop::option::weighted(0.3, any_fragment()),
        tolerance in prop_oneof![3 => Just(0u8), 2 => Just(1), 1 => Just(2)],
        equivalent in any::<bool>(),
        open in any::<bool>(),
        ring in prop::option::of(3u8..6),
        limit in prop_oneof![Just(20_000u32), Just(40)],
        equal in 0u8..6,
    ) {
        let Some(desk) = Desk::new() else { return Ok(()) };
        let c = |n: u8, h: u8, y: u8| atom("C", &format!("C{n}"), Some(f64::from(n)), &[h], &[y]);
        let other = |e: &str, n: u8, h: u8, y: u8| atom(e, &format!("{e}{n}"), None, &[h], &[y]);
        let loose = |e: &str, n: u8, others: &[u8]| {
            AtomSpec { or_valences: others.to_vec(), ..atom(e, &format!("{e}{n}"), None, &[0], &[2, 3]) }
        };
        let nitro = AtomSpec { valence: Some(5), ..other("N", 4, 0, 2) };
        let (atoms, hydrogens) = match equal {
            // Two or three atoms that are the same to LSD as long as no entry tells them apart.
            0 => (vec![c(1, 3, 3), c(2, 2, 3), c(3, 2, 3), other("O", 4, 0, 3), other("O", 5, 0, 3), c(6, 3, 3), other("O", 7, 0, 3)], 10),
            1 => (vec![c(1, 2, 2), c(2, 2, 3), c(3, 1, 2), other("N", 4, 0, 2), other("N", 5, 0, 2), c(6, 3, 3), other("O", 7, 0, 3)], 8),
            // How many bonds S has is open: thioether, sulfoxide or sulfone, with two equal oxygens.
            4 => (vec![c(1, 3, 3), c(2, 2, 3), c(3, 2, 3), loose("O", 4, &[]), loose("O", 5, &[]), loose("S", 6, &[4, 6]), c(7, 3, 3)], 10),
            // A nitrogen of a nitro group beside one that may be: in some combinations both are the same to LSD.
            5 => (vec![c(1, 3, 3), c(2, 2, 3), c(3, 3, 3), nitro, loose("N", 5, &[5]), loose("O", 6, &[]), loose("O", 7, &[])], 8),
            _ => (vec![c(1, 0, 2), c(2, 1, 3), c(3, 2, 3), c(4, 3, 3), c(5, 3, 3), c(6, 3, 3), other("O", 7, 0, 2)], 12),
        };
        let mut p = Problem { atoms, hydrogens: Some(hydrogens), long_range: tolerance, long_range_reach: 4, ..Problem::default() };
        p.links = links.into_iter().enumerate().map(|(i, l)| LinkSpec { id: format!("link-{i}"), ..l }).collect();
        p.bonds = bonds.into_iter().filter(|(a, b)| a != b).map(|(a, b)| bond(a + 1, b + 1)).collect();
        p.rules = rule.into_iter().collect();
        p.fragments = fragment.into_iter().collect();
        p.forbidden_rings = ring.into_iter().collect();
        if equivalent && equal != 5 {
            p.atoms[3].class = Some(7);
            p.atoms[4].class = Some(7);
        }
        if open {
            p.atoms[1].hydrogens = vec![0, 1, 2];
            p.atoms[2].hydrogens = vec![1, 2, 3];
        }
        let folder = tempfile::tempdir().unwrap();
        let naive = search_with(&Naive, &p, folder.path(), LIMITS, &desk.cancel, &|_| {});
        let folder = tempfile::tempdir().unwrap();
        let lsd = search_with(&desk.engine, &p, folder.path(), Limits { solutions: limit, ..LIMITS }, &desk.cancel, &|_| {});
        let names = |r: &SearchResult| r.candidates.iter().map(|c| c.identity.clone()).collect::<BTreeSet<_>>();
        // Which of two equal oxygens is which is no question as long as nobody asks it: LSD then lists one of both ways.
        let same = |a: &SearchResult, b: &SearchResult| names(a) == names(b) && (!matches!(equal, 2 | 3) || all_of(a) == all_of(b));
        if lsd.outcome == Outcome::SolutionLimit && limit == 40 {
            prop_assert!(all_of(&lsd).is_subset(&all_of(&naive)));
        } else {
            prop_assert_eq!(lsd.outcome, naive.outcome, "{:?}", lsd.message);
            prop_assert!(same(&lsd, &naive), "{} of {} structures", names(&lsd).len(), names(&naive).len());
        }
    }
}

fn any_rule() -> impl Strategy<Value = RuleSpec> {
    let of = prop_oneof![
        prop::sample::subsequence((0..7).collect::<Vec<usize>>(), 1..=3).prop_map(AtomSet::Atoms),
        prop_oneof![Just("C"), Just("O"), Just("N")].prop_map(|e| AtomSet::Element(e.into())),
        (1u8..=3).prop_map(AtomSet::Hybrid),
        (0u8..=3).prop_map(AtomSet::CarbonWithHydrogens),
    ];
    let count = prop_oneof![Just(Count::Exactly), Just(Count::AtLeast), Just(Count::AtMost)];
    let atoms = prop::sample::subsequence((0..7).collect::<Vec<usize>>(), 1..=2);
    (atoms, count, 0u8..=3, of).prop_map(|(atoms, count, n, of)| RuleSpec { id: "rule".into(), atoms, count, n, of })
}

/// Two or three atoms in a row; any of them may be one of the problem, whether it can be or not.
fn any_fragment() -> impl Strategy<Value = FragmentSpec> {
    let element = prop_oneof![1 => Just(None), 3 => Just(Some("C".to_owned())), 1 => Just(Some("O".to_owned()))];
    let hydrogens = prop_oneof![2 => Just(Vec::new()), 1 => (0u8..=3).prop_map(|h| vec![h])];
    let atom = (element, hydrogens, prop::option::weighted(0.3, 0usize..7))
        .prop_map(|(element, hydrogens, is)| FragmentAtom { element, hybrid: Vec::new(), hydrogens, is });
    (prop::collection::vec(atom, 2..=3), prop_oneof![2 => Just(0u8), 1 => Just(1)], any::<bool>()).prop_map(
        |(atoms, order, required)| FragmentSpec {
            bonds: (1..atoms.len()).map(|i| (i - 1, i, order)).collect(),
            id: "fragment".into(),
            name: String::new(),
            required,
            atoms,
        },
    )
}

/// C6H12O with C=O, CH, CH2 and three CH3, two of which are equivalent.
fn methylpentanone(links: Vec<LinkSpec>, tolerance: u8) -> Problem {
    let c = |n: u8, h: u8, y: u8| atom("C", &format!("C{n}"), Some(f64::from(n)), &[h], &[y]);
    let mut atoms = vec![c(1, 0, 2), c(2, 1, 3), c(3, 2, 3), c(4, 3, 3), c(5, 3, 3), c(6, 3, 3)];
    atoms.push(atom("O", "O1", None, &[0], &[2]));
    atoms[3].class = Some(1);
    atoms[4].class = Some(1);
    Problem { atoms, hydrogens: Some(12), links, long_range: tolerance, long_range_reach: 4, ..Problem::default() }
}

#[test]
fn what_lsd_would_take_for_more_is_not_told() {
    let Some(desk) = Desk::new() else { return };
    let part = |element: Option<&str>, hydrogens: &[u8], is: Option<usize>| FragmentAtom {
        element: element.map(str::to_owned),
        hybrid: Vec::new(),
        hydrogens: hydrogens.to_vec(),
        is,
    };
    let forbidden = |atoms: Vec<FragmentAtom>| {
        let bonds = (1..atoms.len()).map(|i| (i - 1, i, 0)).collect();
        let fragment = FragmentSpec { id: "f".into(), name: String::new(), required: false, atoms, bonds };
        Problem { fragments: vec![fragment], ..methylpentanone(vec![link(LinkKind::Hmbc, 1, 3)], 0) }
    };
    let any = part(None, &[], None);
    let mut near = link(LinkKind::Cosy, 2, 3);
    near.reach = Some((2, 3));
    for (name, p) in [
        // The atom is a CH3, a carbon, and only one atom: none of these fragments can occur, and nothing is forbidden.
        ("other hydrogens", forbidden(vec![part(Some("C"), &[1], Some(5)), any.clone()])),
        ("other element", forbidden(vec![part(Some("O"), &[], Some(5)), any.clone()])),
        ("one atom twice", forbidden(vec![part(None, &[], Some(2)), any.clone(), part(None, &[], Some(2))])),
        // This one can.
        ("the atom itself", forbidden(vec![part(Some("C"), &[3], Some(5)), part(Some("C"), &[2], None)])),
        // Error 242, if LSD were told so.
        ("COSY from two bonds", methylpentanone(vec![near], 0)),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let naive = search_with(&Naive, &p, folder.path(), LIMITS, &desk.cancel, &|_| {});
        let lsd = desk.search(&p);
        assert_eq!((lsd.outcome, all_of(&lsd)), (Outcome::Solutions, all_of(&naive)), "{name}");
    }
}

#[test]
fn equal_heteroatoms_are_told_apart_where_an_entry_names_one() {
    let Some(desk) = Desk::new() else { return };
    // Dimethoxyethane and its isomers: CH3, two CH2, two ether oxygens, CH3. LSD takes the oxygens for one another. Told that
    // the first methyl group has the second oxygen as its neighbour, it found nothing at all.
    let c = |n: u8, h: u8| atom("C", &format!("C{n}"), None, &[h], &[3]);
    let o = |n: u8| atom("O", &format!("O{n}"), None, &[0], &[3]);
    let atoms = vec![c(1, 3), c(2, 2), c(3, 2), o(4), o(5), c(6, 3)];
    let plain = Problem { atoms, hydrogens: Some(10), ..Problem::default() };
    let rule = |atoms: &[usize], count, n, of: AtomSet| RuleSpec {
        id: format!("rule-{atoms:?}-{of:?}"),
        atoms: atoms.iter().map(|i| i - 1).collect(),
        count,
        n,
        of,
    };
    let compare = |name: &str, p: &Problem| {
        let folder = tempfile::tempdir().unwrap();
        let naive = search_with(&Naive, p, folder.path(), LIMITS, &desk.cancel, &|_| {});
        let lsd = desk.search(p);
        let names = |r: &SearchResult| r.candidates.iter().map(|c| c.identity.clone()).collect::<BTreeSet<_>>();
        assert_eq!((lsd.outcome, names(&lsd)), (naive.outcome, names(&naive)), "{name}");
        lsd.combinations[0].solutions
    };
    let all = compare("nothing said", &plain);
    let methyl = || AtomSet::CarbonWithHydrogens(3);
    for (name, rules) in [
        ("C1 has O5", vec![rule(&[1], Count::Exactly, 1, AtomSet::Atoms(vec![4]))]),
        ("C1 has O4", vec![rule(&[1], Count::Exactly, 1, AtomSet::Atoms(vec![3]))]),
        ("O5 has no CH3", vec![rule(&[5], Count::AtMost, 0, methyl())]),
        ("O4 has no CH3", vec![rule(&[4], Count::AtMost, 0, methyl())]),
        (
            "O4 and C2, O5 and C3",
            vec![
                rule(&[2], Count::Exactly, 1, AtomSet::Atoms(vec![3])),
                rule(&[3], Count::Exactly, 1, AtomSet::Atoms(vec![4])),
            ],
        ),
    ] {
        compare(name, &Problem { rules, ..plain.clone() });
    }
    // Of three equal oxygens two are said to be equivalent.
    let mut three = plain.clone();
    three.atoms.push(o(7));
    three.links = vec![LinkSpec { reach: Some((2, 4)), ..link(LinkKind::Hmbc, 1, 2) }];
    (three.atoms[3].class, three.atoms[4].class) = (Some(1), Some(1));
    compare("equivalent by symmetry", &three);
    // A rule about both leaves them as they are: no more solutions than necessary.
    let rules = vec![rule(&[4, 5], Count::AtLeast, 0, methyl())];
    assert_eq!(compare("a rule about both", &Problem { rules, ..plain.clone() }), all);
    for required in [true, false] {
        let part = |element: &str, is| FragmentAtom {
            element: Some(element.into()),
            hybrid: Vec::new(),
            hydrogens: Vec::new(),
            is,
        };
        let atoms = vec![part("C", Some(1)), part("O", Some(4))];
        let bonds = vec![(0, 1, 0)];
        let fragment = FragmentSpec { id: "f".into(), name: String::new(), required, atoms, bonds };
        compare("C2-O5 as a fragment", &Problem { fragments: vec![fragment], ..plain.clone() });
    }
}

#[test]
fn a_long_coupling_of_equivalent_protons_is_one_exception() {
    let Some(desk) = Desk::new() else { return };
    // 4-Methylpentan-2-one: from the two methyl groups to the C=O it is four bonds. LSD gets a line for each of them.
    let methyls = LinkSpec { b: vec![3, 4], ..link(LinkKind::Hmbc, 1, 4) };
    let p = methylpentanone(vec![methyls, link(LinkKind::Hmbc, 1, 3), link(LinkKind::Hmbc, 1, 6)], 1);
    let folder = tempfile::tempdir().unwrap();
    let naive = search_with(&Naive, &p, folder.path(), LIMITS, &desk.cancel, &|_| {});
    assert_eq!(all_of(&desk.search(&p)), all_of(&naive));
    let strict = desk.search(&Problem { long_range: 0, ..p });
    assert!(strict.candidates.len() < naive.candidates.len());
}

#[test]
fn lengths_that_exclude_each_other_are_no_solution() {
    let Some(desk) = Desk::new() else { return };
    // Neighbours by COSY, two bonds apart by HMBC: LSD stops with "error 258".
    let mut far = link(LinkKind::Hmbc, 2, 3);
    far.reach = Some((3, 3));
    let found = desk.search(&methylpentanone(vec![link(LinkKind::Cosy, 2, 3), far], 0));
    assert_eq!(found.outcome, Outcome::NoSolution);
    assert!(found.message.unwrap().contains("258"));
}

/// Atoms 1 to 6, protons on 2 to 6; one or several atoms on each side, usual reach, a shorter or a longer one.
fn any_link() -> impl Strategy<Value = LinkSpec> {
    let side = |from: usize| {
        prop_oneof![
            4 => (from..=6).prop_map(|i| vec![i]),
            1 => prop::sample::subsequence((from..=6).collect::<Vec<_>>(), 2..=5),
            1 => Just(vec![4, 5]),
        ]
    };
    let kind = prop_oneof![3 => Just(LinkKind::Hmbc), 1 => Just(LinkKind::Cosy)];
    let reach = prop_oneof![5 => Just(0u8), 1 => Just(1), 1 => Just(2), 1 => Just(3)];
    (kind, side(1), side(2), reach, any::<bool>())
        .prop_map(|(kind, a, b, reach, narrow)| {
            let minus = |side: Vec<usize>| side.into_iter().map(|i| i - 1).collect::<Vec<_>>();
            let (from, to) = kind.usual_reach();
            let reach = match reach {
                0 => None,
                1 if narrow && kind == LinkKind::Hmbc => Some((to, to)),
                1 => Some((from, from)),
                more => Some((from, to + more - 1)),
            };
            LinkSpec { id: String::new(), kind, a: minus(a), b: minus(b), used: true, reach }
        })
        .prop_filter("a pair of different atoms", |l| l.a.iter().any(|a| l.b.iter().any(|b| a != b)))
}

#[test]
fn lsd_and_trying_everything_agree() {
    let Some(desk) = Desk::new() else { return };
    // C6H10O with an sp2 CH that may sit anywhere; few correlations, some of them longer or open.
    let mut p = Problem {
        atoms: vec![
            atom("C", "C1", Some(198.0), &[0], &[2]),
            atom("C", "C2", Some(155.0), &[0], &[2]),
            atom("C", "C3", Some(124.0), &[1], &[2]),
            atom("C", "C4", Some(31.7), &[3], &[3]),
            atom("C", "C5", Some(27.7), &[3], &[3]),
            atom("C", "C6", Some(20.7), &[3], &[3]),
            atom("O", "O1", None, &[0], &[2]),
        ],
        hydrogens: Some(10),
        ..Problem::default()
    };
    let compare = |p: &Problem| {
        let folder = tempfile::tempdir().unwrap();
        let naive = search_with(&Naive, p, folder.path(), LIMITS, &desk.cancel, &|_| {});
        let lsd = desk.search(p);
        assert_eq!(lsd.outcome, naive.outcome);
        assert_eq!(all_of(&lsd), all_of(&naive));
        lsd.candidates.len()
    };
    let open = compare(&p);
    p.links = hmbc(&[(2, 5), (3, 5), (1, 4)]);
    let some = compare(&p);
    // COSY links with a reach of their own, up to four bonds and beyond.
    for reach in [4, 5] {
        let mut q = p.clone();
        q.links.push(link(LinkKind::Cosy, 3, 6));
        q.links[3].reach = Some((3, reach));
        compare(&q);
    }
    p.links[2].reach = Some((2, 4));
    p.links.push(link(LinkKind::Hmbc, 6, 3));
    p.links[3].b = vec![2, 4];
    let far = compare(&p);
    p.long_range = 1;
    p.long_range_reach = 4;
    let tolerant = compare(&p);
    // The tolerance covers COSY as well: CH and CH3 may be neighbours or one bond further apart.
    p.links.push(link(LinkKind::Cosy, 3, 6));
    let coupled = compare(&p);
    assert!(coupled > 0);
    p.long_range = 0;
    assert!(compare(&p) < coupled);
    p.long_range = 1;
    p.forbidden_rings = vec![3];
    p.atoms[2].hydrogens = vec![0, 1, 2];
    p.atoms[5].hydrogens = vec![2, 3];
    compare(&p);
    assert!(open > far && far > 0 && tolerant > far, "{open} {some} {far} {tolerant}");
}
