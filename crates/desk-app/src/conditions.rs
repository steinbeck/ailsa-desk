//! What is demanded of a structure beside the correlations: bonds, rules, fragments, settings. What each entry carries, what
//! a new one would leave, and the input an engine gets from all of them.

use crate::app::App;
use crate::engines;
use crate::insight::{culprit, with_lab};
use crate::why::because;
use case_engine::engine::Line;
use case_engine::insight::{Carried, assumptions};
use case_engine::lsd::Reach;
use case_engine::problem::Statement;
use case_engine::search::{SearchResult, search_with};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Bond, Entity, Hybrid, Id, Origin, SearchOutcome};
use desk_core::problem_of::{Posed, number, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use ts_rs::TS;

/// Structures left under some conditions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Effect {
    pub structures: u32,
    /// Otherwise there may be more.
    pub complete: bool,
    pub outcome: SearchOutcome,
}

/// A condition and what would be left without it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Condition {
    /// Id of a bond, a rule or a fragment; `ring:3`, `bredt` or `extra` for settings.
    pub id: String,
    pub text: Text,
    pub without: Effect,
    /// For a bond to an atom that was settled along with it: what would be left if that were open again as well.
    pub together: Option<Together>,
}

/// The oxygen of a C=O is sp2 only because somebody said so together with the bond. Taking back the bond alone would leave
/// half of the assumption in place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Together {
    pub text: Text,
    pub without: Effect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Conditions {
    /// With everything that is entered now.
    pub now: Effect,
    pub items: Vec<Condition>,
}

fn effect(outcome: case_engine::search::Outcome, structures: usize) -> Effect {
    Effect {
        structures: u32::try_from(structures).unwrap_or(u32::MAX),
        complete: outcome.is_complete(),
        outcome: crate::search::outcome(outcome),
    }
}

/// A condition by its name, for as long as nobody has searched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Named {
    pub id: String,
    pub text: Text,
}

/// Correlations and equivalent atoms have places of their own.
fn conditions_of(posed: &Posed) -> Vec<Statement> {
    let elsewhere = |s: &Statement| matches!(s, Statement::Link { .. } | Statement::Equivalent { .. });
    posed.problem.statements().into_iter().filter(|s| !elsewhere(s)).collect()
}

pub fn list(state: &State) -> Vec<Named> {
    let posed = pose(state);
    let name = |s: &Statement| Named { id: s.to_string(), text: culprit(state, &posed, s).text };
    conditions_of(&posed).iter().map(name).collect()
}

/// Atoms at the ends of a bond whose hybridisation a person or an AI settled, with the possibilities they had before.
fn settled_with(app: &App, state: &State, bond: &Id) -> Vec<(Atom, Vec<Hybrid>)> {
    let Some(bond) = state.get::<Bond>(bond) else { return Vec::new() };
    let ends = [&bond.a, &bond.b].into_iter().filter_map(|id| state.get::<Atom>(id));
    // A shift says something about a carbon. Nothing measured says it about these.
    let decided = |a: &&Atom| matches!(a.hybrid.origin, Origin::Human | Origin::Ai { .. }) && !a.hybrid.is_open();
    let said = ends.filter(|a| a.shift.is_none()).filter(decided);
    let before = |atom: &Atom| {
        let open = app.with_desk(|desk| {
            let changes = desk.journal().entries().iter().rev().flat_map(|e| e.changes.iter().rev());
            Ok(changes.filter(|c| c.id == atom.id).find_map(|c| match c.before.as_deref() {
                Some(Entity::Atom(a)) if a.hybrid.is_open() => Some(a.hybrid.allowed.clone()),
                _ => None,
            }))
        });
        open.ok().flatten()
    };
    said.filter_map(|a| Some((a.clone(), before(a)?))).collect()
}

/// What would be left without a bond and without what was settled along with it.
fn without_both(app: &App, state: &State, posed: &Posed, bond: &Id) -> Result<Option<Together>, Refusal> {
    let settled = settled_with(app, state, bond);
    if settled.is_empty() {
        return Ok(None);
    }
    let mut problem = posed.problem.clone();
    problem.bonds.retain(|b| b.id != bond.as_str());
    let mut names = Vec::new();
    for (atom, before) in &settled {
        let place = posed.atoms.iter().position(|id| *id == atom.id);
        if let Some(spec) = place.and_then(|i| problem.atoms.get_mut(i)) {
            spec.hybrid = before.iter().map(|h| number(*h)).collect();
        }
        let hybrid = match atom.hybrid.decided() {
            Some(Hybrid::Sp) => "sp",
            Some(Hybrid::Sp2) => "sp2",
            _ => "sp3",
        };
        names.push(format!("{} {hybrid}", atom.label));
    }
    let found =
        with_lab(app, |lab| Ok(search_with(lab.engine, &problem, lab.folder, lab.limits, lab.cancel, &|_| {})))?;
    let text = Text::same(names.join(", "));
    Ok(Some(Together { text, without: effect(found.outcome, found.candidates.len()) }))
}

/// Searches once more without each condition. The answers come from LSD whatever engine is chosen, because only an engine
/// that knows which atom is which can answer; an input written by hand has no part in them.
pub fn carried(app: &App, state: &State) -> Result<Conditions, Refusal> {
    let posed = pose(state);
    let statements = conditions_of(&posed);
    crate::insight::add_up(&posed)?;
    let (now, items) = with_lab(app, |lab| assumptions(lab, &posed.problem, &statements, &|_| {}))?;
    let item = |c: Carried| {
        let id = c.statement.to_string();
        Ok(Condition {
            text: culprit(state, &posed, &c.statement).text,
            without: effect(c.without.outcome, c.without.structures),
            together: match &c.statement {
                Statement::Bond { id } => without_both(app, state, &posed, &Id::from(id.as_str()))?,
                _ => None,
            },
            id,
        })
    };
    Ok(Conditions {
        now: effect(now.outcome, now.structures),
        items: items.into_iter().map(item).collect::<Result<_, Refusal>>()?,
    })
}

/// What would be left after a command, without carrying it out.
pub fn attempt(app: &App, command: &Command) -> Result<Effect, Refusal> {
    let state = app.with_desk(|desk| desk.rehearse(&Actor::Human, command))?;
    let posed = pose(&state);
    let result: SearchResult =
        with_lab(app, |lab| Ok(search_with(lab.engine, &posed.problem, lab.folder, lab.limits, lab.cancel, &|_| {})))?;
    Ok(effect(result.outcome, result.candidates.len()))
}

/// A line of an input and the entry it was made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct InputLine {
    pub text: String,
    /// The atom, correlation, bond, rule or fragment, if it is one.
    pub from: Option<Id>,
    /// Its name for people; also that of a setting.
    pub what: Option<Text>,
}

/// What the engine is given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EngineInput {
    pub engine: String,
    pub lines: Vec<InputLine>,
    /// Further files the input names.
    pub files: BTreeMap<String, String>,
    /// Combinations of the open alternatives; each has an input of its own.
    pub combinations: Vec<Vec<String>>,
    pub skipped: u32,
    /// Why there is no input.
    pub problem: Option<Text>,
    pub by_hand: Option<InputByHand>,
}

/// The text written by a person that is searched instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct InputByHand {
    pub text: String,
    /// Why it cannot be searched.
    pub problem: Option<Text>,
    /// Places outside the folder of the run that it makes LSD open.
    pub outside: Vec<FileElsewhere>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FileElsewhere {
    pub command: String,
    pub path: String,
}

fn outside(reaches: Vec<Reach>) -> Vec<FileElsewhere> {
    // Places LSD would write to are refused, not listed.
    reaches.into_iter().filter(|r| !r.writes).map(|r| FileElsewhere { command: r.command, path: r.path }).collect()
}

pub fn input(app: &App, state: &State, combination: usize) -> EngineInput {
    let posed = pose(state);
    let combinations = posed.problem.combinations(state.search().max_combinations as usize);
    let (lines, files, problem) = match engines::generated(&posed, Some(combination)) {
        Ok(input) => (input.lines.iter().map(|line| named(state, &posed, line)).collect(), input.files, None),
        Err(problem) => (Vec::new(), BTreeMap::new(), Some(problem)),
    };
    EngineInput {
        engine: posed.engine.clone(),
        lines,
        files,
        combinations: combinations.list.into_iter().map(|c| c.choices).collect(),
        skipped: combinations.skipped,
        problem,
        by_hand: posed.by_hand.as_ref().map(|text| look(app, &posed, text)),
    }
}

/// Checks a text before it is taken over or run.
pub fn look_at(app: &App, state: &State, text: &str) -> InputByHand {
    look(app, &Posed { by_hand: Some(text.to_owned()), ..pose(state) }, text)
}

fn look(app: &App, posed: &Posed, text: &str) -> InputByHand {
    InputByHand {
        text: text.to_owned(),
        problem: engines::by_hand(app, posed).err().map(|e| e.text),
        outside: outside(case_engine::lsd::reaches(text)),
    }
}

fn named(state: &State, posed: &Posed, line: &Line) -> InputLine {
    let with = |from: Option<Id>, what: Option<Text>| InputLine { text: line.text.clone(), from, what };
    let setting = |what: Text| with(None, Some(what));
    match line.from.as_str() {
        "" => with(None, None),
        "extra" => setting(text!("added by hand", "von Hand ergänzt")),
        "bredt" => setting(text!("double bonds at bridgeheads allowed", "Doppelbindungen am Brückenkopf erlaubt")),
        "long_range" => {
            setting(text!("correlations that may reach further", "Korrelationen, die weiter reichen dürfen"))
        }
        "max_solutions" => setting(text!(
            "one more than the largest number of assignments, to notice a list cut short",
            "eine mehr als die größte Zahl der Zuordnungen, um eine abgeschnittene Liste zu bemerken"
        )),
        from => {
            if let Some(size) = from.strip_prefix("ring:") {
                return setting(text!("no rings of {}", "keine {}-Ringe"; size));
            }
            if let Some(id) =
                from.strip_prefix("atom:").and_then(|n| n.parse().ok()).and_then(|n: usize| posed.atoms.get(n))
            {
                let name = state.get::<Atom>(id).map_or_else(String::new, |a| {
                    let shift = a.shift.map(|s| format!(" ({})", ppm(s))).unwrap_or_default();
                    format!("{}{shift}", a.label)
                });
                return with(Some(id.clone()), Some(Text::same(&name)));
            }
            let id = Id::from(from);
            let statement = posed.problem.statements().into_iter().find(|s| s.to_string() == from);
            // A correlation that follows from the atoms has no statement of its own.
            with(Some(id), statement.map(|s| culprit(state, posed, &s).text))
        }
    }
}

/// Writes a text where a person wants it, with the files it names beside it. A file with other content is never replaced.
pub fn save(path: &Path, text: &str, files: &BTreeMap<String, String>) -> Result<(), Refusal> {
    let trouble = |e: std::io::Error| Refusal {
        code: "cannot_write".into(),
        text: because("The file could not be written: {}.", "Die Datei ließ sich nicht schreiben: {}.", &e),
    };
    let folder = path.parent().unwrap_or(Path::new("."));
    let beside: Vec<_> = files.iter().map(|(name, content)| (folder.join(name), content)).collect();
    if let Some((taken, _)) =
        beside.iter().find(|(p, content)| p.exists() && std::fs::read_to_string(p).ok().as_ref() != Some(*content))
    {
        let name = taken.file_name().unwrap_or_default().to_string_lossy();
        return Err(Refusal::invalid(text!(
            "The input needs a file “{}” beside it, but the folder already has another one of this name. Choose an empty folder.",
            "Die Eingabe braucht die Datei „{}“ neben sich, im Ordner liegt aber schon eine andere mit diesem Namen. Wähle einen leeren Ordner.";
            name
        )));
    }
    for (path, content) in beside {
        std::fs::write(path, content).map_err(trouble)?;
    }
    std::fs::write(path, text).map_err(trouble)
}
