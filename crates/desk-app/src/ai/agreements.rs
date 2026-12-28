//! Which agreements were given here: by the person at this computer, in this app.
//!
//! A project file goes from hand to hand and says who agreed to what. That is a record and no permission, or whoever sends a
//! project could agree in the name of whoever opens it. So the app keeps a note in its own folder: the mark drawn when the
//! agreement was given, and the seal of the project at that step. An agreement in a project counts if there is such a note.
//! The mark alone would not be enough: it could be copied from one project into another.
//!
//! What the note cannot tell: somebody else goes on working on the same project and gives it back. The agreement then still
//! counts, as it was given for this project.

use crate::app::lock;
use desk_core::desk::Desk;
use desk_core::model::{Consent, Entity};
use desk_core::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Says nothing about project, recipient or person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Given {
    mark: String,
    seal: String,
}

pub struct Agreements {
    file: PathBuf,
    /// Marks of the open project that were given here.
    here: Mutex<BTreeSet<String>>,
}

impl Agreements {
    pub fn new(data: &Path) -> Self {
        Self { file: data.join("agreements.json"), here: Mutex::default() }
    }

    /// Without a readable file nobody has agreed to anything: people are asked again.
    fn notes(&self) -> Vec<Given> {
        std::fs::read(&self.file).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    fn keep(&self, notes: &[Given]) -> std::io::Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = self.file.with_extension("json.new");
        std::fs::write(&new, serde_json::to_vec_pretty(notes)?)?;
        std::fs::rename(new, &self.file)
    }

    /// Whether this agreement of the open project was given here.
    pub fn knows(&self, consent: &Consent) -> bool {
        !consent.mark.is_empty() && lock(&self.here).contains(&consent.mark)
    }

    /// Finds out for a project that is being opened which of its agreements were given here.
    pub fn look_up(&self, desk: &Desk) {
        let mut here = BTreeSet::new();
        let consents: Vec<&Consent> = desk.state().all::<Consent>().filter(|c| !c.mark.is_empty()).collect();
        if !consents.is_empty() {
            let notes = self.notes();
            for consent in consents {
                let given = desk.journal().entries().iter().find(|e| {
                    let gives = |after: &Entity| matches!(after, Entity::Consent(c) if c.mark == consent.mark);
                    e.changes.iter().any(|c| c.after.as_deref().is_some_and(gives))
                });
                let fits = |step: u64| {
                    let seal = desk.store().seal(step).ok();
                    notes.iter().any(|n| n.mark == consent.mark && Some(&n.seal) == seal.as_ref())
                };
                if given.is_some_and(|e| fits(e.step)) {
                    here.insert(consent.mark.clone());
                }
            }
        }
        *lock(&self.here) = here;
    }

    /// Takes a note of an agreement given with this step. If it cannot be written, the agreement counts until the project
    /// is closed.
    pub fn add(&self, store: &Store, step: u64, mark: &str) {
        lock(&self.here).insert(mark.to_owned());
        let Ok(seal) = store.seal(step) else { return };
        let mut notes = self.notes();
        notes.push(Given { mark: mark.to_owned(), seal });
        let _ = self.keep(&notes);
    }

    pub fn forget(&self, mark: &str) {
        lock(&self.here).remove(mark);
        let mut notes = self.notes();
        let before = notes.len();
        notes.retain(|n| n.mark != mark);
        if notes.len() < before {
            let _ = self.keep(&notes);
        }
    }
}
