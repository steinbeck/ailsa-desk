//! The search itself, what it takes from the project and what it leaves there.

use super::{Drawing, install, problem};
use crate::app::{App, lock};
use crate::candidates::{Candidate, CandidateAtom, CandidateBond};
use ::lookup::{Database, Formula, Found, Problem, Query, Signal, Tolerance, build_index};
use desk_core::command::Command;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{Actor, Atom, Conclusion, Kind, Lookup, Peak, PeakRole, Spectrum, SpectrumKind};
use desk_core::state::State;
use desk_core::text;
use desk_net::Stop;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// More signals than any compound of the database has carbon atoms.
const MOST_SIGNALS: usize = 400;
const MOST_HITS: usize = 200;

/// What is asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupAsked")]
pub struct Asked {
    pub signals: Vec<Signal>,
    /// Without a formula all compounds are compared.
    pub formula: Option<String>,
    /// ppm; without it the usual tolerance, which depends on the shift.
    pub tolerance: Option<f64>,
    /// Number of results wanted.
    pub most: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "LookupAnswer")]
pub struct Answer {
    pub found: Found,
    /// The formula as it was understood, in Hill order.
    pub formula: Option<String>,
    pub seconds: f64,
    /// The open project now says that somebody looked.
    pub noted: bool,
}

/// What the open project offers for a search.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "LookupSuggestion")]
pub struct Suggestion {
    pub signals: Vec<Signal>,
    pub formula: Option<String>,
}

/// The 13C signals of the project: those of its carbon atoms, or the peaks if there are no atoms yet.
pub(super) fn suggest(state: &State) -> Suggestion {
    let mut seen = BTreeSet::new();
    let mut signals: Vec<Signal> = Vec::new();
    for atom in state.all::<Atom>().filter(|a| a.element == "C") {
        let Some(shift) = atom.shift else { continue };
        // Equivalent atoms share a signal; it was measured once.
        if atom.equivalent.as_ref().is_none_or(|e| seen.insert(e.clone())) {
            signals.push(Signal { shift, hydrogens: atom.hydrogens.decided() });
        }
    }
    if signals.is_empty() {
        let carbon = state
            .all::<Spectrum>()
            .filter(|s| s.kind == SpectrumKind::Carbon)
            .map(|s| state.all::<Peak>().filter(|p| p.spectrum == s.id && p.role == PeakRole::Signal).collect())
            .find(|peaks: &Vec<&Peak>| !peaks.is_empty());
        signals = carbon
            .unwrap_or_default()
            .iter()
            .filter_map(|p| Some(Signal { shift: *p.at.first()?, hydrogens: None }))
            .collect();
    }
    signals.sort_by(|a, b| b.shift.total_cmp(&a.shift));
    let sample = state.sample();
    let formula = Formula::parse(&sample.formula, i32::from(sample.charge)).map(|f| f.to_string());
    Suggestion { signals, formula }
}

/// Compares signals with the database. Open to people only; an AI is refused, and the attempt is recorded.
pub fn search(app: &Arc<App>, actor: &Actor, asked: &Asked) -> Result<Answer, Refusal> {
    if *actor != Actor::Human {
        return Err(refuse(app, actor));
    }
    if asked.signals.is_empty() {
        return Err(Refusal::invalid(text!(
            "Enter at least one 13C shift.",
            "Gib mindestens eine 13C-Verschiebung ein."
        )));
    }
    if asked.signals.len() > MOST_SIGNALS || asked.signals.iter().any(|s| !s.shift.is_finite()) {
        return Err(Refusal::invalid(text!(
            "This is not a list of 13C signals.",
            "Das ist keine Liste von 13C-Signalen."
        )));
    }
    if asked.tolerance.is_some_and(|t| !(0.01..=20.0).contains(&t)) {
        return Err(Refusal::invalid(text!(
            "The tolerance must lie between 0.01 and 20 ppm.",
            "Die Toleranz muss zwischen 0.01 und 20 ppm liegen."
        )));
    }
    let formula = match asked.formula.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        None => None,
        Some(f) => Some(Formula::parse(f, 0).ok_or_else(|| {
            Refusal::invalid(text!("“{}” is not a molecular formula.", "„{}“ ist keine Summenformel."; f))
        })?),
    };
    let formula_text = formula.as_ref().map(ToString::to_string);
    let library = &app.lookup;
    let installed = install::installed(&library.folder()).ok_or_else(|| Refusal {
        code: "missing".into(),
        text: text!(
            "The reference database is not on this computer.",
            "Die Referenzdatenbank ist nicht auf diesem Rechner."
        ),
    })?;

    let stop = Stop::default();
    std::mem::replace(&mut *lock(&library.searching), stop.clone()).stop();
    let begun = Instant::now();
    let query = Query {
        signals: asked.signals.clone(),
        formula,
        tolerance: asked.tolerance.map_or(Tolerance::Usual, Tolerance::Fixed),
        most: asked.most.map_or(50, |m| m as usize).clamp(1, MOST_HITS),
    };
    let cancelled = || stop.is_stopped();
    let ask = || {
        let _reading = library.using.read().unwrap_or_else(PoisonError::into_inner);
        Database::open(&installed.database)?.search(&query, &installed.list, &cancelled)
    };
    let found = match ask() {
        // The list follows from the database and is made again if something happened to it.
        Err(Problem::Index(_)) => {
            let alone = library.using.write().unwrap_or_else(PoisonError::into_inner);
            Database::open(&installed.database)
                .and_then(|database| build_index(&database, &installed.list, &cancelled, &mut |_, _| {}))
                .map_err(|e| problem(&e))?;
            drop(alone);
            ask()
        }
        found => found,
    }
    .map_err(|e| problem(&e))?;
    let seconds = begun.elapsed().as_secs_f64();

    // Before anybody sees the answer. If the note cannot be written, there is no answer.
    let noted = app.state().is_ok();
    if noted {
        note(app, actor, asked, formula_text.clone(), &installed.name)?;
    }
    Ok(Answer { found, formula: formula_text, seconds, noted })
}

/// The conclusion that stands now.
fn standing(state: &State) -> Option<desk_core::model::Id> {
    state.all::<Conclusion>().filter(|c| !c.withdrawn).last().map(|c| c.id.clone())
}

fn note(app: &Arc<App>, actor: &Actor, asked: &Asked, formula: Option<String>, database: &str) -> Result<(), Refusal> {
    let signals = u32::try_from(asked.signals.len()).unwrap_or(u32::MAX);
    let command = Command::AppRecord { what: "lookup".into() };
    app.change(|desk| {
        let conclusion = standing(desk.state());
        let new = Lookup {
            id: desk.next_id(Kind::Lookup),
            by: actor.clone(),
            allowed: true,
            signals,
            formula: formula.clone(),
            tolerance: asked.tolerance,
            database: database.to_owned(),
            conclusion,
        };
        let text = text!(
            "Compared {} ⟨signal|signals⟩ with known compounds",
            "{} ⟨Signal|Signale⟩ mit bekannten Verbindungen verglichen";
            signals
        );
        // Looking twice at the same thing is one fact.
        let known =
            desk.state().all::<Lookup>().last().is_some_and(|l| Lookup { id: new.id.clone(), ..l.clone() } == new);
        desk.record(actor, command, None, |tx| {
            if known {
                return Ok(Done::new(text));
            }
            let id = tx.new_id(Kind::Lookup);
            tx.put(Lookup { id: id.clone(), ..new });
            Ok(Done::with(text, vec![id]))
        })
    })?;
    Ok(())
}

/// Refuses an AI and records that it tried.
fn refuse(app: &Arc<App>, actor: &Actor) -> Refusal {
    let recorded = app.change(|desk| {
        let conclusion = standing(desk.state());
        desk.record(&Actor::App, Command::AppRecord { what: "lookup refused".into() }, None, |tx| {
            let id = tx.new_id(Kind::Lookup);
            tx.put(Lookup {
                id: id.clone(),
                by: actor.clone(),
                allowed: false,
                signals: 0,
                formula: None,
                tolerance: None,
                database: String::new(),
                conclusion,
            });
            let text = text!(
                "An AI wanted to look up known compounds and was refused",
                "Eine KI wollte bekannte Verbindungen nachschlagen und wurde abgewiesen"
            );
            Ok(Done::with(text, vec![id]))
        })
    });
    // Refused in any case; without an open project there is nothing to record in.
    drop(recorded);
    Refusal::not_allowed(text!(
        "Known compounds cannot be looked up here. Derive the structure from the spectra of this project.",
        "Bekannte Verbindungen lassen sich hier nicht nachschlagen. Leite die Struktur aus den Spektren dieses Projekts ab."
    ))
}

/// Parts of names of tools that look things up. None of the app's tools contains one of them.
const TELLING: [&str; 9] = [
    "lookup",
    "look_up",
    "dereplicat",
    "reference_data",
    "known_compound",
    "database",
    "coconut",
    "nmrshiftdb",
    "pubchem",
];

/// For the tool host: an AI called a tool that does not exist. If the name shows that it wanted to look up known
/// compounds, the attempt is recorded and the answer returned.
pub fn asked_by_ai(app: &Arc<App>, actor: &Actor, tool: &str) -> Option<Refusal> {
    let name: String =
        tool.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    TELLING.iter().any(|t| name.contains(t)).then(|| refuse(app, actor))
}

/// Structures of compounds from the database, in the order asked for.
pub(super) fn drawings(app: &App, compounds: &[i64]) -> Result<Vec<Drawing>, Refusal> {
    let installed = install::installed(&app.lookup.folder())
        .ok_or_else(|| problem(&Problem::Io(std::io::ErrorKind::NotFound.into())))?;
    let _reading = app.lookup.using.read().unwrap_or_else(PoisonError::into_inner);
    let database = Database::open(&installed.database).map_err(|e| problem(&e))?;
    let mut drawings = Vec::new();
    for compound in compounds.iter().take(MOST_HITS) {
        let written = database.structure(*compound).map_err(|e| problem(&e))?;
        let drawing = written.and_then(|(smiles, inchi)| draw(app, &smiles, &inchi));
        drawings.push(Drawing { compound: *compound, drawing });
    }
    Ok(drawings)
}

/// `None` if there is no chemistry service or it cannot read the structure; the interface then shows the text.
fn draw(app: &App, smiles: &str, inchi: &str) -> Option<Candidate> {
    #[derive(Deserialize)]
    struct Place {
        id: u32,
        element: String,
        h: u8,
        charge: i8,
        x: f64,
        y: f64,
    }
    #[derive(Deserialize)]
    struct Line {
        a: u32,
        b: u32,
        order: u8,
        aromatic: bool,
    }
    #[derive(Deserialize)]
    struct Layout {
        atoms: Vec<Place>,
        bonds: Vec<Line>,
        smiles: String,
        inchikey: Option<String>,
    }
    let mol = if smiles.is_empty() { json!({ "inchi": inchi }) } else { json!({ "smiles": smiles }) };
    let answer = app.chem.call("mol.layout", json!({ "mol": mol }), Duration::from_secs(20)).ok()?;
    let layout: Layout = serde_json::from_value(answer).ok()?;
    // Atoms are numbered from 1 in the order of the SMILES, as in the database.
    let in_order = layout.atoms.iter().zip(1..).all(|(a, i)| a.id == i);
    let atoms: Vec<CandidateAtom> = layout
        .atoms
        .into_iter()
        .map(|a| CandidateAtom {
            id: None,
            element: a.element,
            h: a.h,
            charge: a.charge,
            x: a.x,
            y: a.y,
            observed: None,
            predicted: None,
            deviation: None,
            outside: false,
            uncertain: false,
        })
        .collect();
    let bonds = layout
        .bonds
        .iter()
        .map(|l| {
            Some(CandidateBond { a: l.a.checked_sub(1)?, b: l.b.checked_sub(1)?, order: l.order, aromatic: l.aromatic })
        })
        .collect::<Option<Vec<_>>>()?;
    in_order.then(|| Candidate {
        rank: 0,
        key: layout.inchikey.unwrap_or_default(),
        smiles: layout.smiles,
        assignments: 1,
        mean: None,
        largest: None,
        largest_at: None,
        support: None,
        tied: false,
        outside: 0,
        compared: 0,
        atoms,
        bonds,
    })
}
