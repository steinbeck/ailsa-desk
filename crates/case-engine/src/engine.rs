//! What a structure generator has to offer to be used by the app.
//!
//! An engine gets a [`Problem`] and lists structures. It says which parts of a problem it can use; the rest is named in
//! the result and, where a finished structure allows it, checked by the app. How to connect another one is described in
//! `docs/dev/adding-an-engine.md`.

use crate::graph::Structure;
use crate::problem::{Assignment, Problem, Statement};
use crate::search::Cancel;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicU32;
use std::time::Instant;

/// One line of what an engine was given and what it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// Id of a link, bond, rule or fragment; `atom:3` for atom 3 of the problem; `ring:4`, `bredt`, `long_range`,
    /// `max_solutions` or `extra` for settings; empty for what is always there.
    pub from: String,
}

/// Everything an engine is given for one combination of the open alternatives: a file, a command line, whatever it reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub lines: Vec<Line>,
    /// Further files in the same folder: ring and fragment definitions.
    pub files: BTreeMap<String, String>,
    /// Ids of what the engine received in a weaker form or not at all; the finished structures are checked for them.
    pub weakened: Vec<String>,
}

impl Input {
    pub fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            text.push_str(&line.text);
            text.push('\n');
        }
        text
    }
}

/// What [`Engine::unavailable`] says if the program is not where it should be.
pub const MISSING: &str = "the engine is missing";

/// Why an engine cannot work on a problem, known before it is started. The words here are for the record; the app has its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Unable {
    #[error("the engine takes {most} atoms at most, the problem has {has}")]
    TooManyAtoms { most: usize, has: usize },
    /// More statements than fit into one input.
    #[error("the engine takes {most} commands at most, the problem needs {has}")]
    TooManyStatements { most: usize, has: usize },
    /// `bonds` if the element is known, but not with so many.
    #[error("the engine does not know the element {element}{} ({label})", bonds.map(|v| format!(" with valence {v}")).unwrap_or_default())]
    UnknownElement { element: String, bonds: Option<u8>, label: String },
    /// Such an atom has double bonds, or the engine does not take it: N and P with five bonds, S with six.
    #[error("the engine takes {element} with {bonds} bonds only if it has double bonds ({label})")]
    WithoutDoubleBonds { element: String, bonds: u8, label: String },
    /// An entry names one of several equal atoms, and there is no way to tell the engine which.
    #[error("the engine cannot tell {label} from equal atoms, because no other atom carries a proton")]
    EqualAtoms { label: String },
    #[error("the engine knows no charged atoms")]
    Charged,
    #[error("{text}")]
    Other { text: String },
}

impl From<String> for Unable {
    fn from(text: String) -> Self {
        Self::Other { text }
    }
}

/// The parts of a problem an engine may or may not be able to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// Which atom carries how many hydrogens; the total is part of the formula.
    Hydrogens,
    Hybridisation,
    /// Correlations of 2D spectra.
    Links,
    Bonds,
    Rules,
    Fragments,
    ForbiddenRings,
    /// Atoms equivalent by symmetry.
    Symmetry,
    Bredt,
    /// Input lines written by hand.
    Extra,
}

impl Part {
    pub const ALL: [Self; 10] = [
        Self::Hydrogens,
        Self::Hybridisation,
        Self::Links,
        Self::Bonds,
        Self::Rules,
        Self::Fragments,
        Self::ForbiddenRings,
        Self::Symmetry,
        Self::Bredt,
        Self::Extra,
    ];

    /// Can the app find out from a finished structure whether this part is satisfied?
    fn is_checked(self, assigned: bool) -> bool {
        match self {
            // Without named atoms their kinds are compared as a whole: as many CH3, CH2 ... as the problem has.
            Self::Hydrogens | Self::Hybridisation | Self::Fragments | Self::ForbiddenRings => true,
            Self::Links | Self::Bonds | Self::Rules | Self::Symmetry => assigned,
            Self::Bredt | Self::Extra => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abilities {
    /// Node `i` of a structure is atom `i` of the problem. An engine that cannot say so knows the formula only, and is
    /// run once for all open alternatives together.
    pub assigns_atoms: bool,
    /// Parts it can use, at least in a weaker form.
    pub uses: Vec<Part>,
}

/// A part of the problem the engine did not use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unused {
    pub part: Part,
    /// What it consists of, for parts made of single statements.
    pub ids: Vec<String>,
    /// The app removed the structures that violate it.
    pub checked: bool,
}

impl Abilities {
    /// What `problem` contains and an engine with these abilities leaves aside.
    pub fn unused(&self, problem: &Problem) -> Vec<Unused> {
        Part::ALL
            .into_iter()
            .filter(|part| !self.uses.contains(part))
            .filter_map(|part| {
                let ids: Vec<String> = match part {
                    Part::Hydrogens | Part::Hybridisation => Vec::new(),
                    _ => problem.statements().iter().filter(|s| part_of(s) == part).map(Statement::to_string).collect(),
                };
                let present = match part {
                    Part::Hydrogens | Part::Hybridisation => !problem.atoms.is_empty(),
                    _ => !ids.is_empty(),
                };
                present.then(|| Unused { part, ids, checked: part.is_checked(self.assigns_atoms) })
            })
            .collect()
    }
}

fn part_of(statement: &Statement) -> Part {
    match statement {
        Statement::Link { .. } => Part::Links,
        Statement::Bond { .. } => Part::Bonds,
        Statement::Rule { .. } => Part::Rules,
        Statement::Fragment { .. } => Part::Fragments,
        Statement::Ring { .. } => Part::ForbiddenRings,
        Statement::Bredt => Part::Bredt,
        Statement::Equivalent { .. } => Part::Symmetry,
        Statement::Extra => Part::Extra,
        Statement::Hydrogens { .. } => Part::Hydrogens,
        // Double bonds and bonds are counted together: what an engine knows about one it knows about the other.
        Statement::Hybridisation { .. } | Statement::Valence { .. } => Part::Hybridisation,
    }
}

/// One run: a problem with every open question answered.
pub struct Task<'a> {
    pub problem: &'a Problem,
    /// Empty for engines that do not assign atoms.
    pub assignment: &'a Assignment,
    /// What [`Engine::input`] returned.
    pub input: &'a Input,
    /// A folder of its own, created before the run.
    pub folder: &'a Path,
    pub max_solutions: u32,
    pub deadline: Instant,
    pub cancel: &'a Cancel,
    /// Solutions so far, to be updated now and then.
    pub found: &'a AtomicU32,
}

/// How a run ended. Only `Complete` and `Contradiction` allow the conclusion that there are no further structures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Complete,
    SolutionLimit,
    TimeLimit,
    Cancelled,
    /// Complete without a search: the engine found while reading that the input contradicts itself.
    Contradiction(String),
    /// The engine did not accept the input.
    Refused(String),
    /// It crashed or left something unreadable.
    Failed(String),
}

/// A structure generator.
///
/// It must list *every* structure that satisfies what it was given, each assignment of the atoms separately, and may list
/// structures that violate the parts named in [`Input::weakened`] or missing from its abilities.
pub trait Engine: Sync {
    fn name(&self) -> &'static str;

    fn abilities(&self) -> Abilities;

    /// Why it cannot run on this machine, or `None` if it can.
    fn unavailable(&self) -> Option<String>;

    /// What it will be given. An error means that it cannot work on this problem at all.
    fn input(&self, problem: &Problem, assignment: &Assignment, max_solutions: u32) -> Result<Input, Unable>;

    /// Splits a problem into several of which the engine can be told more, if it receives something in a weaker form. Each
    /// solution of the problem must be a solution of one of them, and theirs must be solutions of the problem. A part may be
    /// split again. Used when a search with the weaker form was cut short. `None` if there is nothing to split or too much.
    fn split(&self, _problem: &Problem, _assignment: &Assignment) -> Option<Vec<Problem>> {
        None
    }

    /// The entries the words of a [`End::Contradiction`] are about. A guess is enough: it is tried before anybody hears of it.
    fn blamed(&self, _problem: &Problem, _words: &str) -> Vec<Statement> {
        Vec::new()
    }

    /// Lists the structures, handing each to `take`. Must return soon after the deadline or a cancellation.
    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End;
}
