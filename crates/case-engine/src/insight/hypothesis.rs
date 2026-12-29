//! Is this structure a solution, and if not, which entries exclude it?
//!
//! The structure is drawn or pasted and does not say which atom is which. All ways to name its atoms are searched for those
//! that violate the fewest statements ([`crate::assign`]). That needs no engine and no list of candidates, so it also
//! answers for problems with too many solutions to list. The engine is asked at the end, with every bond given: it knows
//! the statements the check cannot test, and it is a second opinion.

use super::{Bench, InsightError, Lab};
use crate::assign::{Assigned, assign, kinds_of_problem, kinds_of_structure, written_like};
use crate::check::span;
use crate::graph::Structure;
use crate::problem::{BondSpec, Problem, Statement};
use crate::search::Outcome;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Most assignments that are returned or shown to the engine.
const MOST: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It satisfies everything the problem says.
    Fits,
    /// Every way to name the atoms violates something.
    Excluded,
    /// It is made of other atoms.
    OtherAtoms,
    /// The time was not enough to try everything.
    Unknown,
}

/// Atoms of a kind the structure and the problem have in different numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    /// `H` for the hydrogens of the formula.
    pub element: String,
    pub charge: i8,
    pub valence: u8,
    pub in_problem: u32,
    pub in_structure: u32,
}

/// A statement the structure violates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Against {
    pub statement: Statement,
    /// For links: bonds between the nuclei in this assignment; `None` if no atom carries the proton.
    pub bonds: Option<u8>,
    /// For links: what is allowed.
    pub reach: Option<(u8, u8)>,
}

/// One way to read the structure and what then stands against it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Objection {
    /// With atom `i` of the problem as node `i`.
    pub assignment: Structure,
    /// Without these statements the structure would be a solution.
    pub against: Vec<Against>,
    /// Links longer than usual. The general tolerance covers `long_range` of them; those beyond that number stand against
    /// the structure as well, no matter which.
    pub long: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hypothesis {
    pub verdict: Verdict,
    /// Only for other atoms.
    pub differences: Vec<Difference>,
    /// The structure with the atoms of the problem, if it fits: every way, up to a hundred.
    pub assignments: Vec<Structure>,
    /// If it does not fit: each different set of violated statements among those with the fewest.
    pub objections: Vec<Objection>,
    /// Every assignment violates at least so many.
    pub at_least: usize,
    /// `objections` holds the smallest sets, and all of them.
    pub complete: bool,
    /// Does the engine, given all bonds, come to the same verdict? `None` if it was not asked (something the check can
    /// name already excludes the structure) or did not finish.
    pub confirmed: Option<bool>,
    /// Statements only the engine can test, if it could not be asked.
    pub unchecked: Vec<Statement>,
}

/// Looks for a drawn structure among the solutions, listed or not.
///
/// A nitro group may be drawn with charges or with five bonds at nitrogen; it is read as the problem has it. The time limit
/// of the lab holds for the whole question.
pub fn hypothesis(lab: &Lab<'_>, problem: &Problem, structure: &Structure) -> Result<Hypothesis, InsightError> {
    let bench = Bench::open(lab)?;
    let structure = written_like(problem, structure);
    // The structure answers the question how many bonds each atom has. If atoms are named, there may be several ways to
    // give its atoms to them.
    let (readings, _) = problem.readings();
    let settled: Vec<_> = readings.iter().map(|r| problem.with_valences(&r.valences)).collect();
    let apart = |p: &Problem| differences(p, &structure);
    let nearest = settled.iter().map(|p| apart(p)).min_by_key(Vec::len).unwrap_or_else(|| apart(problem));
    let mut answer = Hypothesis {
        verdict: Verdict::OtherAtoms,
        differences: nearest,
        assignments: Vec::new(),
        objections: Vec::new(),
        at_least: 0,
        complete: false,
        confirmed: None,
        unchecked: Vec::new(),
    };
    if !answer.differences.is_empty() {
        return Ok(answer);
    }
    // The engine has to be asked only once, with everything given; it needs little of the time.
    let until = Instant::now() + bench.remaining() * 3 / 4;
    let same: Vec<&Problem> = settled.iter().map(AsRef::as_ref).filter(|p| apart(p).is_empty()).collect();
    let mut best: Option<(usize, &Problem, Assigned)> = None;
    for (i, p) in same.iter().enumerate() {
        let left = until.saturating_duration_since(Instant::now());
        let found = assign(p, &structure, MOST, Instant::now() + left / u32::try_from(same.len() - i).unwrap_or(1));
        let cost = found.best.first().map_or(usize::MAX, |b| b.cost(p));
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, p, found));
        }
        if cost == 0 {
            break;
        }
    }
    let Some((_, problem, found)) = best else { return Ok(answer) };
    answer.at_least = found.at_least;
    answer.complete = found.complete;
    answer.verdict = match &found.best[..] {
        [first, ..] if first.cost(problem) == 0 => Verdict::Fits,
        [_, ..] if found.at_least > 0 => Verdict::Excluded,
        _ => Verdict::Unknown,
    };
    if answer.verdict != Verdict::Fits {
        answer.objections = found
            .best
            .into_iter()
            .map(|s| Objection {
                against: s.against.iter().map(|statement| explain(problem, &s.structure, statement)).collect(),
                long: s.long,
                assignment: s.structure,
            })
            .collect();
        return Ok(answer);
    }
    answer.assignments = found.best.into_iter().map(|s| s.structure).collect();
    ask_engine(&bench, problem, &mut answer);
    Ok(answer)
}

fn differences(problem: &Problem, structure: &Structure) -> Vec<Difference> {
    let mut counts: BTreeMap<(String, i8, u8), (u32, u32)> = BTreeMap::new();
    for kind in kinds_of_problem(problem) {
        counts.entry(kind).or_default().0 += 1;
    }
    for kind in kinds_of_structure(structure) {
        counts.entry(kind).or_default().1 += 1;
    }
    let hydrogens = structure.nodes.iter().map(|n| u32::from(n.hydrogens)).sum();
    if let Some(needed) = problem.hydrogens {
        counts.insert(("H".into(), 0, 1), (needed, hydrogens));
    }
    let differ = counts.into_iter().filter(|(_, (a, b))| a != b);
    differ
        .map(|((element, charge, valence), (in_problem, in_structure))| Difference {
            element,
            charge,
            valence,
            in_problem,
            in_structure,
        })
        .collect()
}

fn explain(problem: &Problem, structure: &Structure, statement: &Statement) -> Against {
    let link = problem.links.iter().find(|l| matches!(statement, Statement::Link { id } if *id == l.id));
    Against {
        statement: statement.clone(),
        bonds: link.and_then(|l| span(l, structure, &structure.distances())),
        reach: link.map(crate::problem::LinkSpec::effective_reach),
    }
}

/// Gives the engine all bonds. If it finds nothing, one of the statements only it knows must be the reason.
fn ask_engine(bench: &Bench<'_>, problem: &Problem, answer: &mut Hypothesis) {
    let only_engine: Vec<Statement> =
        problem.statements().into_iter().filter(|s| matches!(s, Statement::Bredt | Statement::Extra)).collect();
    let ask = |problem: &Problem, assignment: &Structure| {
        let mut given = problem.clone();
        given.bonds.extend(assignment.bonds.iter().map(|&(a, b, _)| BondSpec { id: format!("drawn-{a}-{b}"), a, b }));
        for (atom, node) in given.atoms.iter_mut().zip(&assignment.nodes) {
            atom.hydrogens = vec![node.hydrogens];
        }
        let near = assignment.neighbours();
        for (i, atom) in given.atoms.iter_mut().enumerate() {
            atom.hybrid = vec![assignment.hybrid(&near, i)];
        }
        let limits = crate::search::Limits { time: bench.remaining().min(Duration::from_secs(10)), ..bench.lab.limits };
        let result = bench.search(&given, limits, true);
        match result.outcome {
            _ if !result.candidates.is_empty() => Some(true),
            Outcome::NoSolution => Some(false),
            _ => None,
        }
    };
    // Lines written by hand may allow one assignment and not another; without them one is as good as the next.
    let tried = if only_engine.contains(&Statement::Extra) { answer.assignments.len() } else { 1 };
    let says: Vec<Option<bool>> = answer.assignments.iter().take(tried).map(|s| ask(problem, s)).collect();
    if says.contains(&Some(true)) {
        answer.confirmed = Some(true);
        return;
    }
    if says.contains(&None) {
        answer.unchecked = only_engine;
        return;
    }
    let Some(first) = answer.assignments.first().cloned() else { return };
    let reasons: Vec<Statement> =
        only_engine.iter().filter(|s| ask(&problem.without(s), &first) == Some(true)).cloned().collect();
    let without_any = only_engine.iter().fold(problem.clone(), |p, s| p.without(s));
    let against = match (&reasons[..], only_engine.len()) {
        // Either of the two, or both together.
        ([], 2) if ask(&without_any, &first) == Some(true) => vec![only_engine],
        ([], _) => {
            // The engine contradicts the check without a reason that can be named.
            answer.confirmed = Some(false);
            answer.verdict = Verdict::Unknown;
            answer.complete = false;
            return;
        }
        (single, _) => single.iter().map(|s| vec![s.clone()]).collect(),
    };
    answer.confirmed = Some(true);
    answer.verdict = Verdict::Excluded;
    answer.at_least = against.iter().map(Vec::len).min().unwrap_or(1);
    answer.assignments.clear();
    answer.objections = against
        .into_iter()
        .map(|statements| Objection {
            assignment: first.clone(),
            against: statements.into_iter().map(|statement| Against { statement, bonds: None, reach: None }).collect(),
            long: Vec::new(),
        })
        .collect();
}
