//! The record of everything that happened, and undo, redo and withdrawal derived from it.

use crate::command::{Command, Recorded};
use crate::model::{Actor, Entity, Id};
use crate::state::{Change, Mismatch, State};
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryKind {
    Do,
    Undo {
        #[ts(type = "number")]
        of: u64,
    },
    Redo {
        #[ts(type = "number")]
        of: u64,
    },
    /// An earlier step taken back on its own, with the later ones kept.
    Withdraw {
        #[ts(type = "number")]
        of: u64,
    },
}

/// One committed step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Entry {
    /// Position in the journal, starting at 1.
    #[ts(type = "number")]
    pub step: u64,
    /// RFC 3339, UTC.
    pub at: String,
    pub actor: Actor,
    pub kind: EntryKind,
    pub command: Recorded,
    /// The reason given by whoever acted.
    pub why: Option<String>,
    /// What happened, for people.
    pub text: Text,
    pub changes: Vec<Change>,
    /// An AI changed what a person had decided; the person was asked and agreed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub agreed: bool,
}

impl Entry {
    /// Something an AI at work has to hear of. What the app notes about itself is none; the formula it read from a file is.
    fn is_news(&self) -> bool {
        let of_the_case =
            self.actor != Actor::App || matches!(self.command.known(), Some(Command::FormulaFromFile { .. }));
        of_the_case && self.command.is_about_the_case()
    }
}

/// Why a step could not be taken back.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HistoryError {
    #[error("there is nothing to undo")]
    NothingToUndo,
    #[error("there is nothing to redo")]
    NothingToRedo,
    #[error("there is no step {0}")]
    NoSuchStep(u64),
    #[error("step {0} records a fact (a search, a transfer) and cannot be taken back")]
    Fact(u64),
    #[error("step {step} cannot be taken back on its own: step {by} built on it")]
    BuiltUpon { step: u64, by: u64 },
}

#[derive(Debug, Clone, Default)]
pub struct Journal {
    entries: Vec<Entry>,
    /// Steps that undo can take back, oldest first.
    done: Vec<u64>,
    /// Steps that redo can bring back, last undone last.
    undone: Vec<u64>,
}

impl Journal {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, step: u64) -> Option<&Entry> {
        self.entries.get(usize::try_from(step.checked_sub(1)?).ok()?)
    }

    pub fn last_step(&self) -> u64 {
        self.entries.len() as u64
    }

    /// The content of the project after a step.
    pub fn state_at(&self, step: u64) -> State {
        self.states_at(&[step]).pop().unwrap_or_default()
    }

    /// The content of the project after each of these steps, in one pass.
    pub fn states_at(&self, steps: &[u64]) -> Vec<State> {
        let mut found = vec![State::default(); steps.len()];
        let mut state = State::default();
        for entry in &self.entries {
            // Each entry was applied once already, in this order.
            if state.apply(&entry.changes).is_err() {
                break;
            }
            for (step, there) in steps.iter().zip(&mut found) {
                if *step == entry.step {
                    *there = state.clone();
                }
            }
        }
        found
    }

    /// Rebuilds journal and state from stored entries, stopping at the first one that does not fit.
    pub fn replay(entries: impl IntoIterator<Item = Entry>) -> (Self, State, Option<Mismatch>) {
        let mut journal = Self::default();
        let mut state = State::default();
        for entry in entries {
            if let Err(mismatch) = state.apply(&entry.changes) {
                return (journal, state, Some(mismatch));
            }
            journal.push(entry);
        }
        (journal, state, None)
    }

    /// The project as it was after a step; 0 is the empty one before the first.
    pub fn state_after(&self, step: u64) -> Result<State, HistoryError> {
        let count = usize::try_from(step).ok().filter(|n| *n <= self.entries.len());
        let mut state = State::default();
        for entry in &self.entries[..count.ok_or(HistoryError::NoSuchStep(step))?] {
            state.apply(&entry.changes).map_err(|_| HistoryError::NoSuchStep(entry.step))?;
        }
        Ok(state)
    }

    /// Steps that changed one of these entities, or something that points to one: for an atom also its correlations.
    pub fn about(&self, ids: &[Id]) -> Vec<u64> {
        let meant = |entity: Option<&Arc<Entity>>| {
            entity.is_some_and(|e| crate::refs::references(e).into_iter().any(|id| ids.contains(id)))
        };
        let concerns = |c: &Change| ids.contains(&c.id) || meant(c.before.as_ref()) || meant(c.after.as_ref());
        self.entries.iter().filter(|e| e.changes.iter().any(concerns)).map(|e| e.step).collect()
    }

    /// An entity as it was last, even if it has been removed since.
    pub fn last_known(&self, id: &Id) -> Option<&Arc<Entity>> {
        let changes = self.entries.iter().rev().flat_map(|e| e.changes.iter().rev());
        changes.filter(|c| &c.id == id).find_map(|c| c.after.as_ref().or(c.before.as_ref()))
    }

    pub fn push(&mut self, entry: Entry) {
        match entry.kind {
            EntryKind::Do | EntryKind::Withdraw { .. } => {
                if entry.command.is_undoable() {
                    self.done.push(entry.step);
                    self.undone.clear();
                } else if entry.command.known().is_none() {
                    // Steps before it cannot be undone one after another without it.
                    self.done.clear();
                    self.undone.clear();
                }
            }
            EntryKind::Undo { of } => {
                self.done.retain(|s| *s != of);
                self.undone.extend(self.can_be_undone(of));
            }
            EntryKind::Redo { of } => {
                self.undone.retain(|s| *s != of);
                self.done.extend(self.can_be_undone(of));
            }
        }
        self.entries.push(entry);
    }

    fn can_be_undone(&self, step: u64) -> Option<u64> {
        self.entry(step).filter(|e| e.command.is_undoable()).map(|e| e.step)
    }

    pub fn next_undo(&self) -> Option<&Entry> {
        self.done.last().and_then(|s| self.entry(*s))
    }

    pub fn next_redo(&self) -> Option<&Entry> {
        self.undone.last().and_then(|s| self.entry(*s))
    }

    pub fn undo(&self) -> Result<(EntryKind, Vec<Change>), HistoryError> {
        let entry = self.next_undo().ok_or(HistoryError::NothingToUndo)?;
        Ok((EntryKind::Undo { of: entry.step }, reversed(&entry.changes)))
    }

    pub fn redo(&self) -> Result<(EntryKind, Vec<Change>), HistoryError> {
        let entry = self.next_redo().ok_or(HistoryError::NothingToRedo)?;
        Ok((EntryKind::Redo { of: entry.step }, entry.changes.clone()))
    }

    /// Takes back one earlier step if nothing later changed the same entities.
    pub fn withdraw(&self, step: u64, state: &State) -> Result<(EntryKind, Vec<Change>), HistoryError> {
        let entry = self.entry(step).ok_or(HistoryError::NoSuchStep(step))?;
        if !entry.command.is_undoable() {
            return Err(HistoryError::Fact(step));
        }
        for change in &entry.changes {
            if state.get_entity(&change.id) != change.after.as_ref() {
                let by = self
                    .entries
                    .iter()
                    .rev()
                    .find(|e| e.step > step && e.changes.iter().any(|c| c.id == change.id))
                    .map_or(step, |e| e.step);
                return Err(HistoryError::BuiltUpon { step, by });
            }
        }
        // The state after the withdrawal must hold together: nothing may point to an entity this step created (and is
        // now gone), and nothing it removed (and is now back) may point to an entity that was removed since.
        let mut after = state.clone();
        let changes = reversed(&entry.changes);
        after.apply(&changes).map_err(|_| HistoryError::NoSuchStep(step))?;
        let last_change_of = |id: &Id| {
            self.entries.iter().rev().find(|e| e.changes.iter().any(|c| &c.id == id)).map_or(step, |e| e.step)
        };
        for change in &changes {
            let broken = match &change.after {
                None => after.entities().find(|e| crate::refs::refers_to(e, &change.id)).map(|e| e.id().clone()),
                Some(back) => crate::refs::references(back)
                    .into_iter()
                    .find(|id| after.get_entity(id).is_none() && crate::refs::refers_to(back, id))
                    .cloned(),
            };
            if let Some(id) = broken {
                return Err(HistoryError::BuiltUpon { step, by: last_change_of(&id) });
            }
        }
        Ok((EntryKind::Withdraw { of: step }, changes))
    }

    /// What others than `actor` changed after `step`: the news for an AI that comes back. Only what
    /// is about the case.
    pub fn since<'a>(&'a self, step: u64, actor: &'a Actor) -> impl Iterator<Item = &'a Entry> {
        self.entries.iter().filter(move |e| e.step > step && !e.actor.is_same(actor) && e.is_news())
    }
}

fn reversed(changes: &[Change]) -> Vec<Change> {
    changes.iter().rev().map(Change::reversed).collect()
}
