//! The content of a project at one moment: the journal folded up to a step.

use crate::model::{Entity, Id, Kind, Sample, SearchSettings, Stored};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use ts_rs::TS;

/// One entity before and after a transaction. `None` before: created; `None` after: removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Change {
    pub id: Id,
    pub before: Option<Arc<Entity>>,
    pub after: Option<Arc<Entity>>,
}

impl Change {
    pub fn reversed(&self) -> Self {
        Self { id: self.id.clone(), before: self.after.clone(), after: self.before.clone() }
    }

    pub fn kind(&self) -> Option<Kind> {
        self.after.as_ref().or(self.before.as_ref()).map(|e| e.kind())
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    entities: BTreeMap<Id, Arc<Entity>>,
    /// Highest number ever used per kind; numbers of removed entities are not used again.
    used: BTreeMap<Kind, u64>,
}

impl State {
    pub fn get_entity(&self, id: &Id) -> Option<&Arc<Entity>> {
        self.entities.get(id)
    }

    pub fn get<T: Stored>(&self, id: &Id) -> Option<&T> {
        self.entities.get(id).and_then(|e| T::of(e))
    }

    /// All entities of a type in the order of their numbers.
    pub fn all<'s, T: Stored + 's>(&'s self) -> impl Iterator<Item = &'s T> {
        self.entities.values().filter_map(|e| T::of(e))
    }

    pub fn entities(&self) -> impl Iterator<Item = &Arc<Entity>> {
        self.entities.values()
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn sample(&self) -> Sample {
        self.get::<Sample>(&"sample".into()).cloned().unwrap_or_else(|| Sample {
            id: "sample".into(),
            formula: String::new(),
            formula_origin: None,
            formula_file: None,
            formulas_declined: Vec::new(),
            charge: 0,
            solvent: None,
            solvent_origin: None,
            exact_mass: None,
        })
    }

    pub fn search(&self) -> SearchSettings {
        self.get::<SearchSettings>(&SearchSettings::ID.into()).cloned().unwrap_or_default()
    }

    /// A copy in which these changes were made, to look at. The project itself changes only through [`crate::desk::Desk`].
    pub fn imagined(&self, changes: &[Change]) -> Option<Self> {
        let mut copy = self.clone();
        copy.apply(changes).ok().map(|()| copy)
    }

    /// Applies changes. The state before them must match, which a journal that was only appended to guarantees.
    pub(crate) fn apply(&mut self, changes: &[Change]) -> Result<(), Mismatch> {
        if let Some(bad) = changes.iter().find(|c| self.entities.get(&c.id) != c.before.as_ref()) {
            return Err(Mismatch(bad.id.clone()));
        }
        for change in changes {
            match &change.after {
                Some(entity) => {
                    let used = self.used.entry(entity.kind()).or_default();
                    *used = (*used).max(change.id.split().1);
                    self.entities.insert(change.id.clone(), Arc::clone(entity));
                }
                None => {
                    self.entities.remove(&change.id);
                }
            }
        }
        Ok(())
    }
}

/// The journal does not fit the state: the file is damaged at this entity.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the record does not fit at {0}")]
pub struct Mismatch(pub Id);

/// A set of changes under construction. Nothing is visible to others until it is committed.
pub struct Transaction<'a> {
    base: &'a State,
    /// Working copy: `None` for a removed entity.
    touched: BTreeMap<Id, Option<Arc<Entity>>>,
    used: BTreeMap<Kind, u64>,
}

impl<'a> Transaction<'a> {
    pub fn new(base: &'a State) -> Self {
        Self { base, touched: BTreeMap::new(), used: base.used.clone() }
    }

    pub fn new_id(&mut self, kind: Kind) -> Id {
        let used = self.used.entry(kind).or_default();
        *used += 1;
        Id::new(kind, *used)
    }

    pub fn put(&mut self, entity: impl Into<Entity>) {
        let entity = entity.into();
        self.touched.insert(entity.id().clone(), Some(Arc::new(entity)));
    }

    pub fn remove(&mut self, id: &Id) {
        self.touched.insert(id.clone(), None);
    }

    pub fn get<T: Stored>(&self, id: &Id) -> Option<&T> {
        match self.touched.get(id) {
            Some(entity) => entity.as_ref().and_then(|e| T::of(e)),
            None => self.base.get(id),
        }
    }

    pub fn exists(&self, id: &Id) -> bool {
        match self.touched.get(id) {
            Some(entity) => entity.is_some(),
            None => self.base.get_entity(id).is_some(),
        }
    }

    pub fn all<T: Stored>(&self) -> Vec<&T> {
        let mut found: BTreeMap<&Id, &T> = self
            .base
            .entities
            .iter()
            .filter(|(id, _)| !self.touched.contains_key(*id))
            .filter_map(|(id, e)| Some((id, T::of(e)?)))
            .collect();
        found.extend(self.touched.iter().filter_map(|(id, e)| Some((id, T::of(e.as_ref()?)?))));
        found.into_values().collect()
    }

    /// What was not there before, as it is now.
    pub(crate) fn new_entities(&self) -> Vec<Arc<Entity>> {
        let new = self.touched.iter().filter(|(id, _)| self.base.get_entity(id).is_none());
        new.filter_map(|(_, entity)| entity.clone()).collect()
    }

    pub fn base(&self) -> &'a State {
        self.base
    }

    /// The differences to the state the transaction started from; entities put back unchanged do not appear.
    pub fn finish(self) -> Vec<Change> {
        self.changes()
    }

    /// The same while the work goes on.
    pub(crate) fn changes(&self) -> Vec<Change> {
        self.touched
            .iter()
            .map(|(id, after)| Change {
                id: id.clone(),
                before: self.base.get_entity(id).cloned(),
                after: after.clone(),
            })
            .filter(|c| c.before != c.after)
            .collect()
    }
}
