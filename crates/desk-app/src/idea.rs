//! Somebody's own idea of the structure: is it among the candidates, and if not, which entries exclude it?
//!
//! Whether it satisfies the entries is worked out by `case_engine::insight::hypothesis` and does not depend on the list of
//! candidates, which may have been cut short. The deviation from the 13C shifts is given in either case: an idea that is
//! excluded and fits the shifts well says something about the entries.

use crate::app::App;
use crate::candidates::{self, Candidate};
use crate::chem::ChemError;
use crate::insight::{add_up, culprit, with_lab};
use crate::search::{LiveState, StoredCandidates};
use crate::why::because;
use case_engine::graph::{FAR, Node, Structure};
use case_engine::insight::{Difference, Hypothesis, InsightError, Lab, Verdict, hypothesis};
use case_engine::problem::Statement;
use desk_core::exec::Refusal;
use desk_core::model::Id;
use desk_core::problem_of::{Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use ts_rs::TS;

/// A structure as somebody writes or draws it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Drawn {
    /// SMILES or InChI.
    Text(String),
    /// `{ atoms: [{ id, element, h, charge }], bonds: [{ a, b, order }] }`, see `python/PROTOCOL.md`.
    Mol(Value),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum IdeaVerdict {
    /// It satisfies all entries and is one of the candidates.
    Among,
    /// It satisfies all entries, but there is no list with it: none yet, or one that was cut short.
    Fits,
    Excluded,
    /// Another formula, other charges or valences.
    OtherAtoms,
    /// There was not enough time to try every assignment.
    Unknown,
}

/// An entry the structure violates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Against {
    /// The atom, correlation, bond, rule or fragment; none for a setting.
    pub id: Option<Id>,
    pub text: Text,
    /// Bonds between the nuclei in this structure, for a correlation; none if no atom carries the proton.
    pub bonds: Option<u8>,
    /// Fewest and most bonds this correlation may span.
    pub reach: Option<[u8; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Idea {
    pub verdict: IdeaVerdict,
    /// With the shifts of the atoms it was assigned to; `rank` is its place among the candidates, 0 without one.
    pub structure: Candidate,
    /// Candidates in the present list.
    pub total: u32,
    /// Right structures of this size usually stay below this mean deviation, in ppm, …
    pub usual_mean: Option<f64>,
    /// … and have no more carbons outside their usual range.
    pub usual_outside: Option<u32>,
    /// Mean deviation of the first candidate, for comparison.
    pub first_mean: Option<f64>,
    /// Smallest mean deviation of all candidates; the order does not follow it strictly. None if not all were compared.
    pub lowest_mean: Option<f64>,
    /// What it has and the formula does not, or the other way round.
    pub differences: Vec<Text>,
    /// Without all entries of one of these groups it would be a candidate. The first group belongs to the assignment shown.
    pub against: Vec<Vec<Against>>,
    /// Every way to assign the signals violates at least so many entries.
    pub at_least: u32,
    /// The groups are the smallest ones, and all of them.
    pub complete: bool,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Reads the structure with the chemistry service. Stereochemistry is left out; the search does not know any.
pub fn read(app: &App, drawn: &Drawn) -> Result<Structure, Refusal> {
    #[derive(Deserialize)]
    struct Atom {
        id: usize,
        element: String,
        h: u8,
        charge: i8,
    }
    #[derive(Deserialize)]
    struct Bond {
        a: usize,
        b: usize,
        order: u8,
    }
    #[derive(Deserialize)]
    struct Mol {
        atoms: Vec<Atom>,
        bonds: Vec<Bond>,
    }
    let mol = match drawn {
        Drawn::Text(text) if text.trim().is_empty() => {
            return Err(Refusal::invalid(text!("Enter a structure first.", "Gib zuerst eine Struktur ein.")));
        }
        Drawn::Text(text) if text.trim().starts_with("InChI=") => json!({ "inchi": text.trim() }),
        Drawn::Text(text) => json!({ "smiles": text.trim() }),
        Drawn::Mol(mol) => mol.clone(),
    };
    let unreadable = |detail: String| {
        let detail = detail.trim_end_matches('.');
        // The sentences the service has of its own; what a library says stands in brackets.
        let german = match detail {
            "the InChI cannot be read" => "Der InChI lässt sich nicht lesen",
            "the SMILES cannot be read" => "Das SMILES lässt sich nicht lesen",
            "the molblock cannot be read or has no atoms" => {
                "Die Zeichnung lässt sich nicht lesen oder hat keine Atome"
            }
            other => {
                return Refusal::invalid(text!(
                    "This is not a structure that can be read ({}).",
                    "Das ist keine lesbare Struktur ({})."; other
                ));
            }
        };
        Refusal::invalid(text!(
            "This is not a structure that can be read: {detail}.",
            "Das ist keine lesbare Struktur: {german}."
        ))
    };
    let answer = app.chem.call("mol.layout", json!({ "mol": mol }), Duration::from_secs(20)).map_err(|e| match e {
        ChemError::Call { kind, message } if kind == "invalid_structure" || kind == "invalid_params" => {
            unreadable(message)
        }
        other => Refusal {
            code: "chem".into(),
            text: because("The structure could not be read: {}.", "Die Struktur ließ sich nicht lesen: {}.", &other),
        },
    })?;
    let mol: Mol = serde_json::from_value(answer).map_err(|e| unreadable(e.to_string()))?;
    let place = |id: usize| mol.atoms.iter().position(|a| a.id == id);
    let bonds = mol.bonds.iter().filter_map(|b| Some((place(b.a)?, place(b.b)?, b.order))).collect::<Vec<_>>();
    let node = |a: &Atom| Node { element: a.element.clone(), hydrogens: a.h, charge: a.charge };
    let structure = Structure::new(mol.atoms.iter().map(node).collect(), bonds, false);
    let distances = structure.distances();
    if (0..structure.nodes.len()).any(|i| distances.between(0, i) == FAR) {
        return Err(Refusal::invalid(text!(
            "These are several molecules. Enter the one the spectra belong to, without counterions and solvents.",
            "Das sind mehrere Moleküle. Gib das eine ein, zu dem die Spektren gehören, ohne Gegenionen und Lösungsmittel."
        )));
    }
    Ok(structure)
}

fn difference(d: &Difference) -> Text {
    let sign = match d.charge {
        0 => String::new(),
        c => format!("{}{}", c.abs(), if c > 0 { "+" } else { "−" }),
    };
    let usual = case_engine::formula::valence(&d.element).is_some_and(|v| v == i32::from(d.valence));
    let what = if usual || d.element == "H" {
        Text::same(format!("{}{sign}", d.element))
    } else {
        text!("{}{sign} with {} ⟨bond|bonds⟩", "{}{sign} mit {} ⟨Bindung|Bindungen⟩"; d.element, d.valence)
    };
    Text::new(
        format!("{}: {} in your structure, {} here", what.en, d.in_structure, d.in_problem),
        format!("{}: {} in Deiner Struktur, {} hier", what.de, d.in_structure, d.in_problem),
    )
}

/// The entries of each group, long correlations beyond the tolerance among them.
fn groups(state: &State, posed: &Posed, found: &Hypothesis) -> Vec<Vec<Against>> {
    let of = |statement: &Statement, bonds, reach: Option<(u8, u8)>| {
        let named = culprit(state, posed, statement);
        Against { id: named.id, text: named.text, bonds, reach: reach.map(|(from, to)| [from, to]) }
    };
    let group = |o: &case_engine::insight::Objection| {
        let mut list: Vec<Against> = o.against.iter().map(|a| of(&a.statement, a.bonds, a.reach)).collect();
        if o.long.len() > usize::from(posed.problem.long_range) {
            let distances = o.assignment.distances();
            for id in &o.long {
                let link = posed.problem.links.iter().find(|l| l.id == *id);
                let bonds = link.and_then(|l| case_engine::check::span(l, &o.assignment, &distances));
                let reach = link.map(case_engine::problem::LinkSpec::effective_reach);
                list.push(of(&Statement::Link { id: id.clone() }, bonds, reach));
            }
        }
        list
    };
    found.objections.iter().map(group).collect()
}

/// Tests a structure against the entries as they are now.
pub fn test(app: &App, state: &State, drawn: &Drawn) -> Result<Idea, Refusal> {
    judge(app, state, &read(app, drawn)?)
}

pub fn judge(app: &App, state: &State, structure: &Structure) -> Result<Idea, Refusal> {
    let posed = pose(state);
    if posed.atoms.is_empty() {
        return Err(Refusal::invalid(text!(
            "There are no atoms yet to compare the structure with.",
            "Es gibt noch keine Atome, mit denen sich die Struktur vergleichen ließe."
        )));
    }
    add_up(&posed)?;
    let (found, ways) = with_lab(app, |lab| {
        let found = hypothesis(lab, &posed.problem, structure)?;
        let ways = ways(lab, &posed, structure, &found)?;
        Ok((found, ways))
    })?;
    let mut against = groups(state, &posed, &found);
    let numbered: Vec<Structure> = ways.iter().map(|w| w.1.clone()).collect();
    let (list, structure) = drawing(app, state, &posed, structure, &numbered)?;
    // The group that belongs to the assignment shown comes first.
    let bonds = |s: &Structure| s.bonds.iter().map(|b| (b.0, b.1)).collect::<Vec<_>>();
    let mut shown: Vec<(usize, usize)> =
        structure.bonds.iter().map(|b| (b.a.min(b.b) as usize, b.a.max(b.b) as usize)).collect();
    shown.sort_unstable();
    if let Some((group, _)) = ways.iter().find(|(_, s)| bonds(s) == shown)
        && let Some(front) = against.get_mut(..=*group)
    {
        front.rotate_right(1);
    }
    let mut idea = Idea {
        verdict: match found.verdict {
            Verdict::Fits => IdeaVerdict::Fits,
            Verdict::Excluded => IdeaVerdict::Excluded,
            Verdict::OtherAtoms => IdeaVerdict::OtherAtoms,
            Verdict::Unknown => IdeaVerdict::Unknown,
        },
        structure,
        total: 0,
        usual_mean: list.0,
        usual_outside: list.1,
        first_mean: None,
        lowest_mean: None,
        differences: found.differences.iter().map(difference).collect(),
        against,
        at_least: count(found.at_least),
        complete: found.complete,
    };
    place_among(app, state, &posed, &numbered, &mut idea);
    Ok(idea)
}

/// Different groups of objections that are followed up.
const GROUPS: usize = 8;

/// The ways to number the atoms, each with the group of objections it belongs to. The shifts tell which one is the best; for
/// a group of objections these are all ways that violate nothing else.
fn ways(
    lab: &Lab<'_>,
    posed: &Posed,
    structure: &Structure,
    found: &Hypothesis,
) -> Result<Vec<(usize, Structure)>, InsightError> {
    let mut ways: Vec<(usize, Structure)> = found.assignments.iter().map(|s| (0, s.clone())).collect();
    for (i, objection) in found.objections.iter().enumerate().take(GROUPS) {
        ways.push((i, objection.assignment.clone()));
        if found.complete {
            let less = objection.against.iter().fold(posed.problem.clone(), |p, a| p.without(&a.statement));
            ways.extend(hypothesis(lab, &less, structure)?.assignments.into_iter().map(|s| (i, s)));
        }
    }
    Ok(ways)
}

/// Usual mean deviation and usual number of carbons outside their range.
type Usual = (Option<f64>, Option<u32>);

/// The structure with coordinates and, if its atoms could be assigned, with its deviations.
fn drawing(
    app: &App,
    state: &State,
    posed: &Posed,
    structure: &Structure,
    ways: &[Structure],
) -> Result<(Usual, Candidate), Refusal> {
    let observed = candidates::observed(&posed.atoms, state, true);
    let alone = case_engine::search::Candidate { identity: String::new(), assignments: ways.to_vec() };
    let stored =
        StoredCandidates { atoms: posed.atoms.clone(), candidates: vec![alone], ..StoredCandidates::default() };
    if !ways.is_empty() && !observed.is_empty() {
        let list = candidates::ranked(app, &stored, &observed, state.sample().solvent.as_deref(), 1)?;
        if let Some(mut first) = list.items.into_iter().next() {
            first.rank = 0;
            return Ok(((list.usual_mean, list.usual_outside), first));
        }
    }
    let drawn = candidates::drawn(app, &stored, ways.first().unwrap_or(structure))?;
    Ok(((None, None), drawn))
}

/// Looks the structure up in the result of the search that follows every change.
fn place_among(app: &App, state: &State, posed: &Posed, ways: &[Structure], idea: &mut Idea) {
    let Some((live, stored)) = app.live.now() else { return };
    let LiveState::Done { outcome, .. } = live.state else { return };
    if live.problem != posed.fingerprint() {
        return;
    }
    idea.total = count(stored.candidates.len());
    let ranked = candidates::list(app, &live.problem, &stored, state, 200).ok();
    idea.first_mean = ranked.as_ref().and_then(|l| l.items.first()).and_then(|c| c.mean);
    let all = ranked.as_ref().filter(|l| l.items.len() == stored.candidates.len());
    idea.lowest_mean = all.and_then(|l| l.items.iter().filter_map(|c| c.mean).min_by(f64::total_cmp));
    if idea.verdict != IdeaVerdict::Fits {
        return;
    }
    let identity = ways.first().map(Structure::identity);
    if stored.candidates.iter().any(|c| Some(&c.identity) == identity.as_ref()) {
        idea.verdict = IdeaVerdict::Among;
        let same = |c: &&Candidate| c.same(&idea.structure);
        idea.structure.rank = ranked.and_then(|l| l.items.iter().find(same).map(|c| c.rank)).unwrap_or(0);
    } else if outcome.is_complete() && !stored.by_hand {
        // Two ways to the same answer that disagree: worth knowing for whoever looks for the fault. The structure itself
        // stays out of the diagnostics.
        app.problems.note(
            "idea",
            "disagree",
            "a structure satisfies all entries, but the complete search did not list it",
        );
    }
}
