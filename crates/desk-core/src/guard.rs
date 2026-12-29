//! What protects people's decisions from an AI that works on the same case.
//!
//! Two rules, checked where changes take effect and not in the instructions to the AI, which it might not follow:
//! an AI does not act on an outdated picture, and it does not change what a person decided unless that person agrees.

use crate::command::Command;
use crate::exec::Refusal;
use crate::journal::{Entry, EntryKind, Journal};
use crate::model::{Actor, Entity, Id, Kind, Link, LinkKind, LinkStatus, SearchSettings};
use crate::state::{Change, State};
use crate::text::Text;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Guard {
    /// For each AI at work the last step it was told about. Who is not in here may not do anything.
    seen: HashMap<String, u64>,
    /// A change of a human decision that the person has agreed to; good for one use.
    agreed: Option<(Actor, Command)>,
}

/// Fields that follow from others or from the data, or only describe them.
const DESCRIBING: &[&str] = &[
    "id",
    "label",
    "named",
    "origin",
    "basis",
    "measured",
    "kind_origin",
    "kind_basis",
    "formula_origin",
    "solvent_origin",
    "reference_basis",
    "height",
    "snr",
    "width_hz",
    "area",
];

fn strip(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|k, _| !DESCRIBING.contains(&k.as_str()));
            map.values_mut().for_each(strip);
        }
        Value::Array(list) => list.iter_mut().for_each(strip),
        _ => {}
    }
}

/// The statements an entity makes, by field.
fn facts(entity: &Entity) -> Map<String, Value> {
    let mut value = serde_json::to_value(entity).unwrap_or_default();
    strip(&mut value);
    match value {
        Value::Object(mut map) => {
            map.remove("type");
            map
        }
        _ => Map::new(),
    }
}

/// True if whoever made an entity with this in it left the field alone. In some fields the usual value is a statement as well: a
/// correlation of the usual reach, an atom without charge, a conclusion that stands.
fn says_nothing(field: &str, value: &Value) -> bool {
    match value {
        Value::Null => field != "reach",
        Value::Bool(b) => !b && field != "withdrawn",
        Value::Number(n) => n.as_f64() == Some(0.0) && field != "charge",
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(_) => false,
    }
}

/// The fields whose content differs.
fn differing(before: &Map<String, Value>, after: &Map<String, Value>) -> HashSet<String> {
    before.keys().chain(after.keys()).filter(|k| before.get(*k) != after.get(*k)).cloned().collect()
}

/// The fields a change is about. A removal is about all of them.
fn touched(change: &Change) -> HashSet<String> {
    match (&change.before, &change.after) {
        (Some(b), Some(a)) => differing(&facts(b), &facts(a)),
        (Some(b), None) => facts(b).keys().cloned().collect(),
        (None, Some(a)) => {
            let map = facts(a);
            if a.kind() == Kind::Search {
                return differing(&facts(&SearchSettings::default().into()), &map);
            }
            map.iter().filter(|(k, v)| !says_nothing(k, v)).map(|(k, _)| k.clone()).collect()
        }
        (None, None) => HashSet::new(),
    }
}

/// True if the entity was worked out by a routine or read from a file, so that whoever started this decided nothing about it.
fn worked_out(entity: &Entity) -> bool {
    let origin = serde_json::to_value(entity).ok().and_then(|v| v.pointer("/origin/from").cloned());
    matches!(origin.as_ref().and_then(Value::as_str), Some("computed" | "measured" | "imported"))
}

/// Commands whose results a routine works out, whoever starts it.
fn is_routine(command: &Command) -> bool {
    matches!(
        command,
        Command::DataImport { .. }
            | Command::PeaksPick { .. }
            | Command::RangesDetect { .. }
            | Command::RangesAnalyse { .. }
            | Command::SpectrumAutoPhase { .. }
            | Command::AtomsPropose {}
            | Command::AtomsRenumber {}
            | Command::LinksPropose { .. }
    )
}

/// What identifies a statement, so that it is recognised when somebody makes it again.
fn content(entity: &Entity) -> Option<Value> {
    let mut map = facts(entity);
    match entity {
        Entity::Bond(_) | Entity::Rule(_) | Entity::Fragment(_) => {
            map.remove("name");
        }
        _ => return None,
    }
    Some(Value::Object(map))
}

/// True if both correlations are of one kind and at least one pair of atoms is in both.
fn same_pair(one: &Link, other: &Link) -> bool {
    let has = |a: &Id, b: &Id| other.a.contains(a) && other.b.contains(b);
    let meets = |a: &Id, b: &Id| has(a, b) || (one.kind == LinkKind::Cosy && has(b, a));
    one.kind == other.kind && one.a.iter().any(|a| one.b.iter().any(|b| meets(a, b)))
}

/// The step in which a person decided against what a new correlation says: by holding back, rejecting or loosening one between
/// the same atoms, or by removing it.
fn decided_against<'a>(journal: &'a Journal, void: &HashSet<u64>, state: &State, new: &Link) -> Option<&'a Entry> {
    if new.status != LinkStatus::Used {
        return None;
    }
    let present = state.all::<Link>().filter(|l| l.id != new.id && same_pair(l, new)).find_map(|link| {
        // What it would be if the new one were an answer to it.
        let answered = Link { status: new.status, reach: new.reach, ..link.clone() };
        let entity = |l: Link| Some(Arc::new(Entity::from(l)));
        let change = Change { id: link.id.clone(), before: entity(link.clone()), after: entity(answered) };
        decided_by_person(journal, void, state, &change)
    });
    present.or_else(|| {
        journal.entries().iter().rev().find(|e| {
            let removed = |c: &Change| match (c.before.as_deref(), &c.after) {
                (Some(Entity::Link(gone)), None) => same_pair(gone, new),
                _ => false,
            };
            e.actor == Actor::Human && !void.contains(&e.step) && e.changes.iter().any(removed)
        })
    })
}

/// Steps that no longer hold because they were undone or taken back.
fn void(journal: &Journal) -> HashSet<u64> {
    let mut void = HashSet::new();
    for entry in journal.entries() {
        match entry.kind {
            EntryKind::Undo { of } => {
                void.insert(of);
                // Undoing a withdrawal brings the step back.
                if let Some(Entry { kind: EntryKind::Withdraw { of: earlier }, .. }) = journal.entry(of) {
                    void.remove(earlier);
                }
            }
            EntryKind::Withdraw { of } => {
                void.insert(of);
            }
            EntryKind::Redo { of } => {
                void.remove(&of);
                if let Some(Entry { kind: EntryKind::Withdraw { of: earlier }, .. }) = journal.entry(of) {
                    void.insert(*earlier);
                }
            }
            EntryKind::Do => {}
        }
    }
    void
}

/// The step in which a person decided what this change would alter, if there is one that still holds.
fn decided_by_person<'a>(
    journal: &'a Journal,
    void: &HashSet<u64>,
    state: &State,
    change: &Change,
) -> Option<&'a Entry> {
    let mut open = touched(change);
    if change.before.is_none() {
        if let Some(Entity::Link(new)) = change.after.as_deref() {
            return decided_against(journal, void, state, new);
        }
        // Something else that is new. Refused only if a person removed exactly this before.
        let new = content(change.after.as_ref()?)?;
        return journal.entries().iter().rev().find(|e| {
            e.actor == Actor::Human
                && !void.contains(&e.step)
                && e.changes
                    .iter()
                    .any(|c| c.after.is_none() && c.before.as_ref().and_then(|b| content(b)) == Some(new.clone()))
        });
    }
    for entry in journal.entries().iter().rev() {
        let Some(earlier) = entry.changes.iter().find(|c| c.id == change.id) else { continue };
        if entry.actor == Actor::App || (void.contains(&entry.step) && entry.actor == Actor::Human) {
            continue;
        }
        let about = touched(earlier);
        if about.is_disjoint(&open) {
            continue;
        }
        if entry.actor == Actor::Human {
            // Undoing a step of one's own only restores what was there; undoing a step of an AI is an objection.
            let own = match entry.kind {
                EntryKind::Do => false,
                EntryKind::Undo { of } | EntryKind::Redo { of } | EntryKind::Withdraw { of } => {
                    journal.entry(of).is_some_and(|e| e.actor == Actor::Human)
                }
            };
            let routine = entry.kind == EntryKind::Do
                && (entry.command.known().is_some_and(is_routine)
                    || (earlier.before.is_none() && earlier.after.as_ref().is_some_and(|a| worked_out(a))));
            if !own && !routine {
                return Some(entry);
            }
        } else {
            // An AI has set these since, with the person's agreement or before the person decided anything.
            for field in about {
                open.remove(&field);
            }
            if open.is_empty() {
                return None;
            }
        }
    }
    None
}

impl Guard {
    /// The AI has been told everything up to this step. The first time, this admits it to the project.
    pub fn saw(&mut self, run: &str, step: u64) {
        let seen = self.seen.entry(run.to_owned()).or_default();
        *seen = (*seen).max(step);
    }

    /// The AI has ended. A tool that is still at work for it changes nothing any more.
    pub fn leave(&mut self, run: &str) {
        self.seen.remove(run);
    }

    /// The AI is at work on this project.
    pub fn knows(&self, run: &str) -> bool {
        self.seen.contains_key(run)
    }

    pub fn seen(&self, run: &str) -> u64 {
        self.seen.get(run).copied().unwrap_or(0)
    }

    /// A person was shown this command of the AI and agreed to it. `None` ends an agreement that was not used.
    pub fn agree(&mut self, agreement: Option<(Actor, Command)>) {
        self.agreed = agreement;
    }

    /// Uses up the agreement if it was given for exactly this.
    pub(crate) fn take_agreement(&mut self, actor: &Actor, command: &Command) -> bool {
        let fits = self.agreed.as_ref().is_some_and(|(a, c)| a == actor && c == command);
        if fits {
            self.agreed = None;
        }
        fits
    }

    /// Refuses a command of an AI that is not at work here or has not heard of all changes others made.
    pub(crate) fn up_to_date(&self, journal: &Journal, actor: &Actor) -> Result<(), Refusal> {
        let Actor::Ai { run, .. } = actor else { return Ok(()) };
        let Some(seen) = self.seen.get(run) else {
            return Err(Refusal {
                code: "not_running".into(),
                text: Text::new(
                    "This AI does not work on this project (any more). Nothing was done.",
                    "Diese KI arbeitet nicht (mehr) an diesem Projekt. Es wurde nichts getan.",
                ),
            });
        };
        let Some(news) = journal.since(*seen, actor).last() else { return Ok(()) };
        Err(Refusal {
            code: "outdated".into(),
            text: Text::new(
                format!(
                    "The project was changed since you last looked (step {}: {}). Nothing was done. Read the news and decide again.",
                    news.step, news.text.en
                ),
                format!(
                    "Das Projekt wurde geändert, seit Du zuletzt hingesehen hast (Schritt {}: {}). Es wurde nichts getan. Lies die Neuigkeiten und entscheide neu.",
                    news.step, news.text.de
                ),
            ),
        })
    }

    /// Refuses changes of an AI to what a person decided, and names the step of that decision. `state` is that before the
    /// changes.
    pub(crate) fn respects_people(
        journal: &Journal,
        state: &State,
        actor: &Actor,
        changes: &[Change],
    ) -> Result<(), (u64, Refusal)> {
        if !matches!(actor, Actor::Ai { .. }) {
            return Ok(());
        }
        let void = void(journal);
        let Some(entry) = changes.iter().find_map(|c| decided_by_person(journal, &void, state, c)) else {
            return Ok(());
        };
        Err((
            entry.step,
            Refusal {
                code: "human_decision".into(),
                text: Text::new(
                    format!(
                        "The user decided this (step {}: {}). It is only changed if the user agrees.",
                        entry.step, entry.text.en
                    ),
                    format!(
                        "Das hat ein Mensch entschieden (Schritt {}: {}). Es wird nur mit Zustimmung geändert.",
                        entry.step, entry.text.de
                    ),
                ),
            },
        ))
    }
}
