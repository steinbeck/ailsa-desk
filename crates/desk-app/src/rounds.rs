//! The searches one after another: what changed between two of them and what that did to the candidates.
//!
//! A search is recorded with the step it was made after, so the entries of each one can be read from the journal. Compared
//! are the entries themselves, not the steps between: what was tried and taken back again does not appear.

use crate::app::App;
use crate::candidates::constitutions;
use crate::insight::name_of_link;
use desk_core::exec::Refusal;
use desk_core::model::named::Named;
use desk_core::model::{
    Actor, Atom, Bond, EngineRun, Fragment, FragmentUse, Hybrid, Id, Link, LinkKind, LinkStatus, NeighbourRule,
    Ranking, RunState, SearchOutcome,
};
use desk_core::problem_of::pose;
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// More rounds than this are not looked at in detail.
const MOST: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ShiftKind {
    Added,
    Removed,
    Changed,
}

/// A difference between the entries of two searches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Shift {
    pub how: ShiftKind,
    /// What it is about; it may be gone by now.
    pub id: Option<Id>,
    pub text: Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Round {
    pub run: Id,
    /// When it was started.
    pub at: String,
    pub actor: Actor,
    /// The entries are those after this step.
    #[ts(type = "number")]
    pub step: u64,
    pub state: RunState,
    pub outcome: SearchOutcome,
    pub structures: u32,
    pub seconds: f64,
    /// Correlations that were allowed to span more bonds than usual.
    pub long_range: u8,
    /// The entries were the same as they are now.
    pub current: bool,
    /// Since the search before.
    pub changes: Vec<Shift>,
    /// Structures the search before had and this one has not; none if one of the two was not complete.
    pub gone: Option<u32>,
    /// Structures the search before did not have; none if one of the two was not complete.
    pub new: Option<u32>,
    /// Whether the first candidate is that of the search before; none without a ranking of both.
    pub first_stays: Option<bool>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// All searches started so far, oldest first.
pub fn list(app: &App) -> Result<Vec<Round>, Refusal> {
    struct Known {
        run: EngineRun,
        at: String,
        actor: Actor,
        then: State,
        first: Option<String>,
    }
    let (now, known) = app.with_desk(|desk| {
        let now = desk.state().clone();
        let all: Vec<EngineRun> = now.all::<EngineRun>().cloned().collect();
        let runs = &all[all.len().saturating_sub(MOST)..];
        let mut then = desk.journal().states_at(&runs.iter().map(|r| r.of_step).collect::<Vec<_>>()).into_iter();
        let known = runs
            .iter()
            .filter_map(|run| {
                let started = desk
                    .journal()
                    .entries()
                    .iter()
                    .find(|e| e.changes.iter().any(|c| c.id == run.id && c.before.is_none()))?;
                Some(Known {
                    at: started.at.clone(),
                    actor: started.actor.clone(),
                    then: then.next()?,
                    first: now
                        .all::<Ranking>()
                        .filter(|k| k.run == run.id)
                        .last()
                        .and_then(|k| k.best.first().map(Named::name)),
                    run: run.clone(),
                })
            })
            .collect::<Vec<_>>();
        Ok((now, known))
    })?;
    let mut present = pose(&now);
    let mut rounds = Vec::with_capacity(known.len());
    for (i, k) in known.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| known.get(i));
        let complete = |k: &Known| k.run.state == RunState::Done && k.run.outcome.is_complete();
        let effect = before.filter(|b| complete(b) && complete(k)).and_then(|b| {
            let (was, is) = (constitutions(app, &b.run.id)?, constitutions(app, &k.run.id)?);
            Some((count(was.difference(&is).count()), count(is.difference(&was).count())))
        });
        let nothing = State::default();
        let mut changes = between(before.map_or(&nothing, |b| &b.then), &k.then);
        changes.extend(settings(before.map(|b| (&b.run, &b.then)), &k.run, &k.then));
        present.problem.long_range = k.run.settings.long_range;
        rounds.push(Round {
            run: k.run.id.clone(),
            at: k.at.clone(),
            actor: k.actor.clone(),
            step: k.run.of_step,
            state: k.run.state,
            outcome: k.run.outcome,
            structures: k.run.structures,
            seconds: k.run.seconds,
            long_range: k.run.settings.long_range,
            current: k.run.problem == present.fingerprint(),
            changes,
            gone: effect.map(|e| e.0),
            new: effect.map(|e| e.1),
            first_stays: before.and_then(|b| Some(b.first.as_ref()? == k.first.as_ref()?)),
        });
    }
    Ok(rounds)
}

/// Entities of a type by id.
fn by_id<'s, T: desk_core::model::Stored + 's>(state: &'s State, id: fn(&T) -> &Id) -> BTreeMap<Id, &'s T> {
    state.all::<T>().map(|e| (id(e), e)).map(|(id, e)| (id.clone(), e)).collect()
}

/// Goes through the entities of both states and asks for the words about each one that differs. `differs` gives the end of
/// the sentence that begins with the name.
fn compare<'s, T: desk_core::model::Stored + PartialEq + 's>(
    (a, b): (&'s State, &'s State),
    id: fn(&T) -> &Id,
    counts: impl Fn(&T) -> bool,
    name: impl Fn(&State, &T) -> Text,
    differs: impl Fn(&T, &T) -> Option<Text>,
    list: &mut Vec<Shift>,
) {
    let (was, is) = (by_id::<T>(a, id), by_id::<T>(b, id));
    let ids: std::collections::BTreeSet<&Id> = was.keys().chain(is.keys()).collect();
    for key in ids {
        let (before, after) = (was.get(key).filter(|e| counts(e)), is.get(key).filter(|e| counts(e)));
        let shift = match (before, after) {
            (None, Some(e)) => (ShiftKind::Added, name(b, e)),
            (Some(e), None) => (ShiftKind::Removed, name(a, e)),
            (Some(x), Some(y)) => match differs(x, y) {
                Some(words) => {
                    let name = name(b, y);
                    let text = Text::new(name.en + &words.en, name.de + &words.de);
                    (ShiftKind::Changed, text)
                }
                None => continue,
            },
            (None, None) => continue,
        };
        list.push(Shift { how: shift.0, id: Some(key.clone()), text: shift.1 });
    }
}

fn label(state: &State, id: &Id) -> String {
    state.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone())
}

/// `CH2 or CH, sp3`.
fn kind_of(a: &Atom) -> Text {
    let hydrogens: Vec<String> = a
        .hydrogens
        .allowed
        .iter()
        .map(|h| match h {
            0 => a.element.clone(),
            1 => format!("{}H", a.element),
            n => format!("{}H{n}", a.element),
        })
        .collect();
    let hybrid: Vec<&str> = a
        .hybrid
        .allowed
        .iter()
        .map(|h| match h {
            Hybrid::Sp => "sp",
            Hybrid::Sp2 => "sp2",
            Hybrid::Sp3 => "sp3",
        })
        .collect();
    let mut words = format!("{}, {}", hydrogens.join("/"), hybrid.join("/"));
    if a.charge != 0 {
        words.push_str(&format!(", {:+}", a.charge));
    }
    match &a.valence {
        Some(v) => {
            let v = desk_core::exec::bonds_named(&v.allowed);
            Text::new(format!("{words}, {} bonds", v.en), format!("{words}, {} Bindungen", v.de))
        }
        None => Text::same(words),
    }
}

/// The entries in which two states differ, as far as a search depends on them.
fn between(a: &State, b: &State) -> Vec<Shift> {
    let mut list = Vec::new();
    let states = (a, b);
    if a.sample().formula != b.sample().formula {
        let formula = b.sample().formula;
        list.push(Shift {
            how: if a.sample().formula.is_empty() { ShiftKind::Added } else { ShiftKind::Changed },
            id: Some("sample".into()),
            text: text!("formula {}", "Summenformel {}"; formula),
        });
    }
    let atom = |_: &State, e: &Atom| {
        let kind = kind_of(e);
        let shift = e.shift.map(|s| format!(" ({})", ppm(s))).unwrap_or_default();
        Text::new(format!("{}{shift}: {}", e.label, kind.en), format!("{}{shift}: {}", e.label, kind.de))
    };
    let atom_differs = |x: &Atom, y: &Atom| {
        let (was, is) = (kind_of(x), kind_of(y));
        if was != is {
            return Some(Text::new(format!(" instead of {}", was.en), format!(" statt {}", was.de)));
        }
        (x.equivalent != y.equivalent).then(|| text!(", other equivalent atoms", ", andere gleichwertige Atome"))
    };
    compare::<Atom>(states, |e| &e.id, |_| true, atom, atom_differs, &mut list);
    let link_differs = |x: &Link, y: &Link| {
        let reach = |l: &Link| l.reach.unwrap_or(l.kind.usual_reach());
        if reach(x) != reach(y) {
            return Some(
                text!(" up to {} bonds instead of {}", " bis zu {} Bindungen statt {}"; reach(y)[1], reach(x)[1]),
            );
        }
        (x.a != y.a || x.b != y.b).then(|| text!(", other atoms", ", andere Atome"))
    };
    compare::<Link>(
        states,
        |e| &e.id,
        // One held back has no part in a search, and the attachment of protons follows from the atoms.
        |l| l.status == LinkStatus::Used && l.kind != LinkKind::OneBond,
        |s, l| Text::same(name_of_link(s, l)),
        link_differs,
        &mut list,
    );
    let bond = |s: &State, e: &Bond| text!("bond {}–{}", "Bindung {}–{}"; label(s, &e.a), label(s, &e.b));
    compare::<Bond>(states, |e| &e.id, |_| true, bond, |_, _| None, &mut list);
    let rule = |s: &State, e: &NeighbourRule| {
        let about = e.atoms.iter().map(|a| label(s, a)).collect::<Vec<_>>().join(", ");
        text!("rule about the neighbours of {}", "Regel über die Nachbarn von {}"; about)
    };
    let rule_differs = |x: &NeighbourRule, y: &NeighbourRule| {
        ((&x.atoms, x.count, x.n, &x.of) != (&y.atoms, y.count, y.n, &y.of)).then(|| text!(", changed", ", geändert"))
    };
    compare::<NeighbourRule>(states, |e| &e.id, |_| true, rule, rule_differs, &mut list);
    let fragment = |_: &State, e: &Fragment| match e.mode {
        FragmentUse::Forbidden => text!("fragment “{}” forbidden", "Fragment „{}“ verboten"; e.name),
        _ => text!("fragment “{}” required", "Fragment „{}“ vorgeschrieben"; e.name),
    };
    let fragment_differs = |x: &Fragment, y: &Fragment| {
        ((x.mode, &x.atoms, &x.bonds) != (y.mode, &y.atoms, &y.bonds)).then(|| text!(", changed", ", geändert"))
    };
    compare::<Fragment>(states, |e| &e.id, |f| f.mode != FragmentUse::Off, fragment, fragment_differs, &mut list);
    list
}

/// Settings that decide which structures fit. Limits only decide how many of them are seen.
fn settings(before: Option<(&EngineRun, &State)>, run: &EngineRun, then: &State) -> Vec<Shift> {
    let usual = desk_core::model::SearchSettings::default();
    let was = before.map_or(&usual, |b| &b.0.settings);
    let is = &run.settings;
    let mut list = Vec::new();
    let mut say = |how, text| list.push(Shift { how, id: None, text });
    if was.long_range != is.long_range {
        let how = if is.long_range > was.long_range { ShiftKind::Added } else { ShiftKind::Changed };
        say(
            how,
            match is.long_range {
                0 => text!("no long-range coupling allowed", "keine Fernkopplung erlaubt"),
                1 => text!("one long-range coupling allowed", "eine Fernkopplung erlaubt"),
                n => text!("{} long-range couplings allowed", "{} Fernkopplungen erlaubt"; n),
            },
        );
    }
    for size in 3..=8u8 {
        let words = || text!("no rings of {}", "keine {}-Ringe"; size);
        match (was.forbidden_rings.contains(&size), is.forbidden_rings.contains(&size)) {
            (false, true) => say(ShiftKind::Added, words()),
            (true, false) => say(ShiftKind::Removed, words()),
            _ => {}
        }
    }
    if was.bredt != is.bredt {
        let how = if is.bredt { ShiftKind::Added } else { ShiftKind::Removed };
        say(how, text!("no double bonds at bridgeheads", "keine Doppelbindungen am Brückenkopf"));
    }
    if was.engine != is.engine {
        say(ShiftKind::Changed, text!("engine {}", "Engine {}"; is.engine));
    }
    let by_hand = |s: Option<&State>| s.and_then(|s| s.search().manual_lsd);
    if by_hand(before.map(|b| b.1)) != by_hand(Some(then)) || was.extra_lsd != is.extra_lsd {
        say(ShiftKind::Changed, text!("LSD input edited by hand", "LSD-Eingabe von Hand bearbeitet"));
    }
    list
}
