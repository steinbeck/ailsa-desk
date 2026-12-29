//! An LSD input written by a person: which atoms it names, which files it reaches for, and a run of exactly this text.
//!
//! Such a run stands apart from the problem in the app. Nothing of it is checked afterwards; the structures are what LSD
//! makes of the text. The commands are those of the LSD manual.

use super::Lsd;
use super::input::ring_file;
use crate::engine::{Abilities, End, Engine, Input, Line, Part, Task, Unable};
use crate::graph::Structure;
use crate::problem::{Assignment, AtomSpec, Problem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Why a text cannot be used as input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ByHandError {
    #[error("it has no MULT command")]
    NoAtoms,
    #[error("the MULT commands do not number the atoms from 1 without a gap")]
    Numbers,
    #[error("“{0}” is not an atom the app can show")]
    Element(String),
    #[error("“{0}” is not a complete MULT command")]
    Mult(String),
    #[error("COUF would overwrite “{0}”")]
    WritesElsewhere(String),
    #[error("“{0}” lies on another computer")]
    OtherComputer(String),
}

/// A place on the disk outside the folder of the run that an input names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    /// `DEFF`, `PATH`, `STOF` ...
    pub command: String,
    pub path: String,
    /// LSD would write there.
    pub writes: bool,
}

/// Words of an input without its comments. A text in quotes is one word and keeps the opening quote. As LSD reads it, a
/// number ends where a letter begins: `BOND 1 2COUF "x"` holds the command COUF.
fn words(text: &str) -> Vec<String> {
    let mut list = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == ';' {
            while chars.next_if(|c| *c != '\n').is_some() {}
        } else if c == '"' {
            let mut word = String::from(c);
            chars.next();
            word.extend(std::iter::from_fn(|| chars.next_if(|c| *c != '"')));
            chars.next();
            list.push(word);
        } else if c.is_whitespace() {
            chars.next();
        } else {
            let mut word = String::new();
            while let Some(c) = chars.next_if(|c| {
                let new = word.ends_with(|w: char| w.is_ascii_digit()) && c.is_alphabetic();
                !new && !c.is_whitespace() && !matches!(c, ';' | '"')
            }) {
                word.push(c);
            }
            list.push(word);
        }
    }
    // What follows EXIT is not read.
    let end = list.iter().position(|w| w == "EXIT").unwrap_or(list.len());
    list.truncate(end);
    list
}

/// Everything outside the folder of the run that the text makes LSD open.
pub fn reaches(text: &str) -> Vec<Reach> {
    let words = words(text);
    let mut found = Vec::new();
    for (i, command) in words.iter().enumerate() {
        // The path is the first text in quotes before the next command; DEFF names a fragment first.
        let path = words[i + 1..].iter().take(2).find_map(|w| w.strip_prefix('"'));
        let path = match (command.as_str(), path) {
            ("DEFF" | "PATH" | "STOF" | "COUF", Some(path)) => path,
            ("FEXP", Some(path)) if path.starts_with('>') => path[1..].trim(),
            _ => continue,
        };
        // A library of skeletons is never in the folder of the run.
        if command == "PATH" || is_elsewhere(path) {
            found.push(Reach { command: command.clone(), path: path.to_owned(), writes: command == "COUF" });
        }
    }
    found
}

fn is_elsewhere(path: &str) -> bool {
    path.contains(['/', '\\', ':']) || path == ".."
}

/// `\\\\server\\share`: opening it makes Windows sign in there with the name and the password hash of the user.
fn is_on_another_computer(path: &str) -> bool {
    let mut start = path.trim_start().chars();
    let slash = |c: Option<char>| matches!(c, Some('/' | '\\'));
    slash(start.next()) && slash(start.next())
}

/// A project from somebody else is searched as soon as it is opened. It must not be able to overwrite a file, which LSD does
/// wherever COUF says, or to make the computer ask another one for a file.
pub(super) fn refuse_harm(text: &str) -> Result<(), ByHandError> {
    for reach in reaches(text) {
        if reach.writes {
            return Err(ByHandError::WritesElsewhere(reach.path));
        }
        if is_on_another_computer(&reach.path) {
            return Err(ByHandError::OtherComputer(reach.path));
        }
    }
    Ok(())
}

/// Symbols with another valence than usual.
const SPECIAL: [(&str, &str, u8); 4] = [("N5", "N", 5), ("P5", "P", 5), ("S4", "S", 4), ("S6", "S", 6)];

/// The atoms the text defines, with nothing else of what it says.
fn atoms(text: &str) -> Result<(Problem, Assignment), ByHandError> {
    let words = words(text);
    let mut found: BTreeMap<usize, (AtomSpec, u8, u8)> = BTreeMap::new();
    for (i, _) in words.iter().enumerate().filter(|(_, w)| *w == "MULT") {
        let rest = &words[i + 1..];
        let bad = || ByHandError::Mult(words[i..].iter().take(5).cloned().collect::<Vec<_>>().join(" "));
        let [number, symbol, hybrid, hydrogens, ..] = rest else { return Err(bad()) };
        let number: usize = number.parse().map_err(|_| bad())?;
        let hybrid: u8 = hybrid.parse().ok().filter(|h| (1..=3).contains(h)).ok_or_else(bad)?;
        let hydrogens: u8 = hydrogens.parse().map_err(|_| bad())?;
        // The charge may be left out; then a command follows, which starts with a letter.
        let charge: i8 = rest.get(4).and_then(|c| c.parse().ok()).unwrap_or(0);
        let special = SPECIAL.iter().find(|(s, _, _)| s == symbol);
        let element = special.map_or(symbol.as_str(), |(_, element, _)| element);
        if element == "H" || !crate::formula::is_known_element(element) {
            return Err(ByHandError::Element(symbol.clone()));
        }
        let atom = AtomSpec {
            element: element.to_owned(),
            label: format!("{element}{number}"),
            shift: None,
            hydrogens: vec![hydrogens],
            hybrid: vec![hybrid],
            charge,
            valence: special.map(|(_, _, valence)| *valence),
            or_valences: Vec::new(),
            class: None,
        };
        if found.insert(number, (atom, hydrogens, hybrid)).is_some() {
            return Err(ByHandError::Numbers);
        }
    }
    if found.is_empty() {
        return Err(ByHandError::NoAtoms);
    }
    if !found.keys().copied().eq(1..=found.len()) {
        return Err(ByHandError::Numbers);
    }
    let mut problem = Problem::default();
    let mut assignment = Assignment { hydrogens: Vec::new(), hybrid: Vec::new() };
    for (atom, hydrogens, hybrid) in found.into_values() {
        problem.atoms.push(atom);
        assignment.hydrogens.push(hydrogens);
        assignment.hybrid.push(hybrid);
    }
    Ok((problem, assignment))
}

/// LSD with a text of its own.
#[derive(Debug, Clone)]
pub struct ByHand {
    lsd: Lsd,
    problem: Problem,
    assignment: Assignment,
    input: Input,
}

impl ByHand {
    /// `files` are further files the text may name: the definitions that belong to the generated input it started from.
    pub fn new(program: &Path, text: &str, files: BTreeMap<String, String>) -> Result<Self, ByHandError> {
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        refuse_harm(&text)?;
        let (problem, assignment) = atoms(&text)?;
        let line = |text: &str| Line { text: text.trim_end().to_owned(), from: String::new() };
        let mut lines: Vec<Line> = text.lines().map(line).collect();
        // LSD never comes back from a LIST in the last line of a file without EXIT. A second EXIT does no harm.
        lines.push(line("EXIT"));
        let mut all: BTreeMap<String, String> = (3..=8).map(|n| (format!("ring{n}"), ring_file(n))).collect();
        all.extend(files);
        let input = Input { lines, files: all, weakened: Vec::new() };
        Ok(Self { lsd: Lsd::new(program), problem, assignment, input })
    }

    /// The atoms named in the text, in its order.
    pub fn problem(&self) -> &Problem {
        &self.problem
    }
}

impl Engine for ByHand {
    fn name(&self) -> &'static str {
        self.lsd.name()
    }

    fn abilities(&self) -> Abilities {
        // The structures do name their atoms, but the search has nothing to combine: the text holds one decision for each.
        Abilities { assigns_atoms: false, uses: Part::ALL.to_vec() }
    }

    fn unavailable(&self) -> Option<String> {
        self.lsd.unavailable()
    }

    fn input(&self, _: &Problem, _: &Assignment, _: u32) -> Result<Input, Unable> {
        Ok(self.input.clone())
    }

    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End {
        self.lsd.run(&Task { problem: &self.problem, assignment: &self.assignment, ..*task }, take)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn atoms_are_read_however_the_commands_are_laid_out() {
        let text =
            "; MULT 9 C 3 3\nMULT 2 O 3 1 -1 MULT\n1 S6 1 0 ; C2\n\tMULT 3 C 3 3\nHSQC 3 3\nEXIT\nMULT 4 C 3 3\n";
        let (problem, assignment) = atoms(text).unwrap();
        let seen: Vec<_> = problem.atoms.iter().map(|a| (a.element.as_str(), a.valence, a.charge)).collect();
        assert_eq!(seen, [("S", Some(6), 0), ("O", None, -1), ("C", None, 0)]);
        assert_eq!((assignment.hydrogens, assignment.hybrid), (vec![0, 1, 3], vec![1, 3, 3]));
    }

    #[test]
    fn what_cannot_be_read_back_is_refused() {
        let kind = |text: &str| atoms(text).map(|_| ()).unwrap_err();
        assert_eq!(kind("LIST L1 1\n"), ByHandError::NoAtoms);
        assert_eq!(kind("MULT 1 C 3 3\nMULT 3 C 3 3\n"), ByHandError::Numbers);
        assert_eq!(kind("MULT 1 C 3 3\nMULT 1 C 3 3\n"), ByHandError::Numbers);
        assert_eq!(kind("VALE X 1 12.0\nMULT 1 X 3 0\n"), ByHandError::Element("X".into()));
        assert!(matches!(kind("MULT 1 C 3\n"), ByHandError::Mult(_)));
        assert!(matches!(kind("MULT 1 C 4 3\n"), ByHandError::Mult(_)));
    }

    #[test]
    fn files_outside_the_folder_are_noticed() {
        let text = "DEFF F1 \"ring3\"\nDEFF F2 \"/home/x/ring4\" ; \"no\"\n; DEFF F3 \"../a\"\nSTOF \"..\\halt\"\nSTOF \"halt\"\nPATH \"Filters\"\nFEXP \">C:rule\"\nFEXP \"NOT F1\"\nCOUF \"count\"\n";
        let list = reaches(text);
        let seen: Vec<(&str, &str)> = list.iter().map(|r| (r.command.as_str(), r.path.as_str())).collect();
        assert_eq!(seen, [("DEFF", "/home/x/ring4"), ("STOF", "..\\halt"), ("PATH", "Filters"), ("FEXP", "C:rule")]);
        assert!(list.iter().all(|r| !r.writes) && refuse_harm(text).is_ok());
        for text in ["COUF \"/etc/hosts\"\n", "COUF\n; x\n\"../../important\"\n", "COUF \"a/b\" EXIT"] {
            assert!(refuse_harm(text).is_err(), "{text}");
        }
        assert!(refuse_harm("EXIT\nCOUF \"/etc/hosts\"\n").is_ok());
        assert!(refuse_harm("BOND 1 2COUF \"/etc/hosts\"\n").is_err(), "a number ends where a letter begins");
        for path in ["\\\\server\\share\\ring", "//server/share/ring", "\\/server/ring"] {
            let refused = refuse_harm(&format!("DEFF F1 \"{path}\"\n"));
            assert_eq!(refused, Err(ByHandError::OtherComputer(path.to_owned())));
        }
    }
}
