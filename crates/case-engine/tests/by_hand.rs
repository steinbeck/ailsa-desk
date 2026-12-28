//! Inputs written by hand, run by LSD itself. Needs LSD: set `AILSA_DESK_LSD` to the program.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use case_engine::lsd::{ByHand, Lsd, read_fragment, write};
use case_engine::problem::{FragmentSpec, Problem};
use case_engine::search::{Cancel, Limits, Outcome, SearchResult, search_with};
use common::{LIMITS, program, round};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn lsd() -> Option<PathBuf> {
    program("AILSA_DESK_LSD")
}

fn run(program: &Path, text: &str, files: BTreeMap<String, String>, limits: Limits) -> SearchResult {
    let engine = ByHand::new(program, text, files).unwrap();
    let folder = tempfile::Builder::new().prefix("Von Hand ").tempdir().unwrap();
    search_with(&engine, engine.problem(), folder.path(), limits, &Cancel::default(), &|_| {})
}

fn names(result: &SearchResult) -> Vec<(&str, usize)> {
    result.candidates.iter().map(|c| (c.identity.as_str(), c.assignments.len())).collect()
}

/// The generated input, taken over unchanged, gives what the search gives.
#[test]
fn the_generated_text_gives_the_same_structures() {
    let Some(lsd) = lsd() else { return };
    let mut problem = Problem { forbidden_rings: vec![3], ..round(2) };
    let carbonyl = read_fragment("SSTR S1 O 2 0\nSSTR S2 C 2 0\nLINK S1 S2\n").unwrap();
    let (atoms, bonds) = (carbonyl.atoms, carbonyl.bonds);
    problem.fragments.push(FragmentSpec { id: "f1".into(), name: String::new(), required: true, atoms, bonds });
    let folder = tempfile::tempdir().unwrap();
    let usual = search_with(&Lsd::new(&lsd), &problem, folder.path(), LIMITS, &Cancel::default(), &|_| {});
    let assignment = &problem.combinations(1).list[0].assignment;
    let input = write(&problem, assignment, 5000);
    let by_hand = run(&lsd, &input.text().replace('\n', "\r\n"), input.files, LIMITS);
    assert_eq!((usual.outcome, by_hand.outcome), (Outcome::Solutions, Outcome::Solutions));
    assert!(usual.candidates.len() > 3 && usual.removed.is_empty(), "{} {:?}", usual.candidates.len(), usual.removed);
    assert_eq!(names(&usual), names(&by_hand));
    // The structures know which atom is which.
    assert!(by_hand.candidates.iter().flat_map(|c| &c.assignments).all(|s| s.assigned));
}

#[test]
fn what_is_changed_by_hand_takes_effect() {
    let Some(lsd) = lsd() else { return };
    let problem = round(3);
    let input = write(&problem, &problem.combinations(1).list[0].assignment, 5000);
    let text = input.text();
    let before = run(&lsd, &text, input.files.clone(), LIMITS).candidates.len();
    // Two rings of the app are at hand without being defined.
    let narrower = text.replace("EXIT", "DEFF F1 \"ring3\"\nDEFF F2 \"ring4\"\nFEXP \"NOT F1 AND NOT F2\"");
    let after = run(&lsd, &narrower, input.files, LIMITS).candidates.len();
    assert!(0 < after && after < before, "{after} of {before}");
}

/// Without EXIT a LIST in the last line sends LSD into an endless loop; without MAXS nothing limits the list.
#[test]
fn careless_inputs_end() {
    let Some(lsd) = lsd() else { return };
    let started = Instant::now();
    let limits = Limits { time: Duration::from_secs(20), solutions: 2000, ..LIMITS };
    let result = run(&lsd, "MULT 1 C 3 3\nMULT 2 C 3 3\nLIST L1 1 2", BTreeMap::new(), limits);
    assert_eq!((result.outcome, result.candidates.len()), (Outcome::Solutions, 1));
    // C12 with a C=O and an ether, nothing known about the connections.
    let mut free = String::new();
    for i in 1..=15 {
        let kind = [
            "C 3 3", "C 3 3", "C 3 3", "C 3 2", "C 3 2", "C 3 2", "C 3 2", "C 3 2", "C 3 2", "C 3 1", "C 3 1", "C 3 1",
            "C 2 0", "O 2 0", "O 3 0",
        ][i - 1];
        free.push_str(&format!("MULT {i} {kind}\n"));
    }
    let result = run(&lsd, &(free + "DUPL 0\n"), BTreeMap::new(), limits);
    assert_eq!(result.outcome, Outcome::SolutionLimit, "{:?}", result.message);
    assert!(!result.candidates.is_empty() && started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
}

#[test]
fn what_lsd_says_comes_through() {
    let Some(lsd) = lsd() else { return };
    let ethane = "MULT 1 C 3 3\nMULT 2 C 3 3\n";
    let refused = run(&lsd, &format!("{ethane}FORM C2H6\n"), BTreeMap::new(), LIMITS);
    assert_eq!(refused.outcome, Outcome::Refused);
    assert!(refused.message.unwrap().contains("Unknown command name: FORM"));
    let odd = run(&lsd, "MULT 1 C 3 3\nMULT 2 O 3 0\n", BTreeMap::new(), LIMITS);
    assert_eq!(odd.outcome, Outcome::NoSolution);
    assert!(odd.message.unwrap().contains("Odd total sum of valences"));
}

/// COUF names a file that LSD writes. Neither a whole input nor added lines may reach outside the folder of the run.
#[test]
fn no_file_outside_is_overwritten() {
    let Some(lsd) = lsd() else { return };
    let folder = tempfile::tempdir().unwrap();
    let precious = folder.path().join("precious.txt");
    std::fs::write(&precious, "precious").unwrap();
    let line = format!("COUF \"{}\"", precious.to_string_lossy().replace('\\', "/"));
    assert!(ByHand::new(&lsd, &format!("MULT 1 C 3 3\nMULT 2 C 3 3\n{line}\n"), BTreeMap::new()).is_err());
    let problem = Problem { extra_lsd: line, ..round(3) };
    let scratch = tempfile::tempdir().unwrap();
    let result = search_with(&Lsd::new(&lsd), &problem, scratch.path(), LIMITS, &Cancel::default(), &|_| {});
    assert_eq!(result.outcome, Outcome::Refused);
    assert_eq!(std::fs::read_to_string(&precious).unwrap(), "precious");
}

/// However a line is spelled: if LSD itself would write to the file it names, it is refused. LSD is the judge of its own
/// grammar, so each spelling is tried with it.
#[test]
fn every_spelling_that_makes_lsd_write_is_refused() {
    let Some(lsd) = lsd() else { return };
    let folder = tempfile::tempdir().unwrap();
    let before = [
        "",
        " ",
        "\t",
        "\u{b}",
        "BOND 1 2",
        "BOND 1 2 ",
        "HMBC (1 2) 1",
        "LIST L1",
        "LIST L1 (1 2)",
        "BOND 1 2A",
        "STOF \"a\"",
        "STOF \"a\n\"",
        "STOF \"EXIT\" ",
        "STOF \";\" ",
        "STOF \"a\\\" ",
        "; x\r",
        "; \"\n",
        "; x\u{0}",
        "EXIT ",
        "EXIT1\n",
        "1EXIT\n",
        "\u{a0}",
        "é ",
    ];
    let between = ["", " ", "\t", "\r", "\n", "\u{c}", "\u{a0}", " ; x\n", " ; \"x\"\n", " 1 ", " x "];
    let mut written = 0;
    for (n, (before, between)) in before.iter().flat_map(|b| between.iter().map(move |t| (b, t))).enumerate() {
        let target = folder.path().join(format!("{n}.txt"));
        let line = format!("{before}COUF{between}\"{}\"\n", target.to_string_lossy().replace('\\', "/"));
        let text = format!("MULT 1 C 3 3\nMULT 2 C 3 3\nBOND 1 2\n{line}EXIT\n");
        let input = folder.path().join("in.lsd");
        std::fs::write(&input, &text).unwrap();
        let done = std::process::Command::new(&lsd).arg(&input).current_dir(folder.path()).output().unwrap();
        if target.exists() {
            written += 1;
            assert!(ByHand::new(&lsd, &text, BTreeMap::new()).is_err(), "{line:?} was let through: {done:?}");
        }
    }
    assert!(written > 20, "only {written} spellings do anything, so this proves little");
}
