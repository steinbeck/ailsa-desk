//! Makes a whole project again from what is left of a damaged one.
//!
//! Each step of the journal holds the entities it touched before and after. So a lost step leaves traces: the next step that
//! touches one of its entities says what the entity was before. A lost step is replaced by a note in the journal with what later
//! steps show of it; the numbers of the others stay.

use crate::carve::{Row, rows};
use crate::command::Command;
use crate::journal::{Entry, EntryKind};
use crate::model::{Actor, Entity, Id};
use crate::refs::{references, refers_to};
use crate::state::{Change, State};
use crate::store::{Result, Store, StoreError, read_entry, sha256_hex, unpack};
use crate::text;
use crate::text::Text;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// More steps than this do not get lost in a row.
const MOST_LOST: u64 = 100_000;

/// What could be saved and what not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mended {
    /// Steps read.
    pub steps: u64,
    /// Steps between them that could not be read. What was at the end of the file and is missing nobody can count.
    pub lost: Vec<u64>,
    /// Steps that contradict the ones before, so that one of them was changed by the fault.
    pub doubtful: Vec<u64>,
    /// Imported files whose content is lost.
    pub files: Vec<String>,
    /// Entities taken out because something they stand on is lost.
    pub removed: Vec<Id>,
}

impl Mended {
    /// For the notice in the window and the record.
    pub fn text(&self) -> Text {
        let list = |steps: &[u64]| steps.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
        let mut parts = vec![text!(
            "This project was put together from a damaged file; {} ⟨step|steps⟩ could be read.",
            "Dieses Projekt wurde aus einer beschädigten Datei zusammengesetzt; {} ⟨Schritt ließ|Schritte ließen⟩ sich lesen.";
            self.steps
        )];
        if !self.lost.is_empty() {
            parts.push(text!(
                "Lost: step {}. What later steps show of it is restored.",
                "Verloren: Schritt {}. Was spätere Schritte davon zeigen, ist wiederhergestellt.";
                list(&self.lost)
            ));
        }
        if !self.doubtful.is_empty() {
            parts.push(text!(
                "Please check step {}: it does not fit the ones before.",
                "Bitte Schritt {} prüfen: Er passt nicht zu den vorigen.";
                list(&self.doubtful)
            ));
        }
        if !self.files.is_empty() {
            parts.push(text!(
                "{} ⟨imported file is lost; import it|imported files are lost; import them⟩ again to see the spectra.",
                "{} ⟨eingelesene Datei ist|eingelesene Dateien sind⟩ verloren; lies sie neu ein, um die Spektren zu sehen.";
                self.files.len()
            ));
        }
        if !self.removed.is_empty() {
            parts.push(text!(
                "{} ⟨entry stood on something lost and was|entries stood on something lost and were⟩ taken out.",
                "{} ⟨Eintrag beruhte auf Verlorenem und wurde|Einträge beruhten auf Verlorenem und wurden⟩ herausgenommen.";
                self.removed.len()
            ));
        }
        parts.push(text!(
            "The newest steps may be missing without a trace.",
            "Die neuesten Schritte können fehlen, ohne dass es auffällt."
        ));
        let join = |of: fn(&Text) -> &String| parts.iter().map(|p| of(p).as_str()).collect::<Vec<_>>().join(" ");
        Text::new(join(|t| &t.en), join(|t| &t.de))
    }
}

/// Reads what is left in the bytes of a damaged project and writes it into a new, empty one. Fails if there is not a single step.
pub fn mend(damaged: &[u8], into: &Store, now: &str) -> Result<Mended> {
    let mut found: BTreeMap<u64, Entry> = BTreeMap::new();
    rows(damaged, |row| {
        if let Row::Step { step, json, sum } = row
            && let Ok(entry) = read_entry(&json, sum)
            && entry.step == step
        {
            found.insert(step, entry);
        }
    });
    // A number far away from the others is not that of a step, and nobody shall count up to it.
    let mut before = 0;
    let far = found.keys().find(|&&step| step - std::mem::replace(&mut before, step) > MOST_LOST).copied();
    if let Some(far) = far {
        found.split_off(&far);
    }
    if found.is_empty() {
        return Err(StoreError::NotAProject);
    }
    let (entries, mut mended) = whole(found, now);
    into.together(|into| {
        for entry in &entries {
            into.append(entry)?;
        }
        let mut problem = None;
        rows(damaged, |row| {
            let kept = match row {
                Row::File { sha256, bytes, zstd } => match unpack(&zstd, bytes) {
                    Ok(content) if sha256_hex(&content) == sha256 => into.put_file(&content).map(|_| ()),
                    _ => Ok(()),
                },
                Row::Artefact { owner, name, media, zstd } => match unpack(&zstd, 1 << 30) {
                    Ok(content) => into.put_artefact(&owner, &name, &media, &content),
                    Err(_) => Ok(()),
                },
                Row::Line { run, line, json } => into.put_line(&run, line, &json),
                Row::Step { .. } => Ok(()),
            };
            problem = problem.take().or(kept.err());
        });
        problem.map_or(Ok(()), Err)
    })?;
    let mut state = State::default();
    for entry in &entries {
        state.apply(&entry.changes).map_err(|e| StoreError::Damaged(e.to_string()))?;
    }
    for source in state.all::<crate::model::SourceFiles>() {
        for file in &source.files {
            if !into.has_file(&file.sha256)? {
                mended.files.push(file.path.clone());
            }
        }
    }
    // The last step says in the record what happened; only now it is known completely.
    let step = entries.len() as u64 + 1;
    let (removed, changes) = stand_on_nothing(&state);
    mended.removed = removed;
    into.append(&note(step, now, mended.text(), changes))?;
    Ok(mended)
}

fn note(step: u64, at: &str, text: Text, changes: Vec<Change>) -> Entry {
    Entry {
        step,
        at: at.to_owned(),
        actor: Actor::App,
        kind: EntryKind::Do,
        command: Command::AppRecord { what: "mended".into() }.into(),
        why: None,
        text,
        changes,
        agreed: false,
    }
}

/// A journal without gaps and contradictions.
fn whole(mut found: BTreeMap<u64, Entry>, now: &str) -> (Vec<Entry>, Mended) {
    let last = found.keys().next_back().copied().unwrap_or(0);
    let mut mended = Mended { steps: found.len() as u64, ..Mended::default() };
    let mut entries: Vec<Entry> = Vec::new();
    let mut state = State::default();
    let mut add = |entry: Entry, state: &mut State| {
        // Made to fit just before, so nothing can go wrong.
        let _ = state.apply(&entry.changes);
        entries.push(entry);
    };
    let mut at = now.to_owned();
    for step in 1..=last {
        let Some(mut entry) = found.remove(&step) else {
            mended.lost.push(step);
            // A gap ends with what the steps up to the next gap show of it.
            let ends = found.contains_key(&(step + 1));
            let changes = if ends { shown_by(&found, step + 1, &state) } else { Vec::new() };
            let text = text!(
                "This step could not be read from the damaged file.",
                "Dieser Schritt ließ sich aus der beschädigten Datei nicht lesen."
            );
            add(note(step, &at, text, changes), &mut state);
            continue;
        };
        at.clone_from(&entry.at);
        let mut fits = true;
        for change in &mut entry.changes {
            let present = state.get_entity(&change.id).cloned();
            if change.before != present {
                fits = false;
                change.before = present;
            }
        }
        if !fits {
            mended.doubtful.push(step);
        }
        add(entry, &mut state);
    }
    (entries, mended)
}

/// What the steps from `from` to the next gap say about entities before they touched them, where it differs from `state`.
fn shown_by(found: &BTreeMap<u64, Entry>, from: u64, state: &State) -> Vec<Change> {
    let mut seen = BTreeSet::new();
    let mut changes = Vec::new();
    for (n, (step, entry)) in found.range(from..).enumerate() {
        if *step != from + n as u64 {
            break;
        }
        for change in &entry.changes {
            if seen.insert(change.id.clone()) && state.get_entity(&change.id) != change.before.as_ref() {
                changes.push(Change {
                    id: change.id.clone(),
                    before: state.get_entity(&change.id).cloned(),
                    after: change.before.clone(),
                });
            }
        }
    }
    changes
}

/// Entities that point to something that is gone: a mere reference is taken away, what cannot do without it goes.
fn stand_on_nothing(state: &State) -> (Vec<Id>, Vec<Change>) {
    let mut left: BTreeMap<Id, Arc<Entity>> = state.entities().map(|e| (e.id().clone(), Arc::clone(e))).collect();
    let mut removed = Vec::new();
    loop {
        let broken: Vec<(Id, Vec<Id>)> = left
            .iter()
            .map(|(id, e)| {
                let missing = references(e).into_iter().filter(|r| !left.contains_key(*r) && refers_to(e, r));
                (id.clone(), missing.cloned().collect::<Vec<_>>())
            })
            .filter(|(_, missing)| !missing.is_empty())
            .collect();
        if broken.is_empty() {
            break;
        }
        for (id, missing) in broken {
            let Some(entity) = left.get_mut(&id) else { continue };
            if !let_go(Arc::make_mut(entity), &missing) {
                left.remove(&id);
                removed.push(id);
            }
        }
    }
    let changes = state
        .entities()
        .map(|e| Change { id: e.id().clone(), before: Some(Arc::clone(e)), after: left.get(e.id()).cloned() })
        .filter(|c| c.before != c.after)
        .collect();
    (removed, changes)
}

/// Takes references away that an entity can do without. False if it needs one of them.
fn let_go(entity: &mut Entity, missing: &[Id]) -> bool {
    let gone = |id: &Option<Id>| id.as_ref().is_some_and(|id| missing.contains(id));
    match entity {
        Entity::Atom(a) if gone(&a.peak) => a.peak = None,
        Entity::Link(l) if gone(&l.peak) => l.peak = None,
        Entity::Note(n) if gone(&n.about) => n.about = None,
        Entity::Range(r) if r.atoms.iter().any(|a| missing.contains(a)) => r.atoms.retain(|a| !missing.contains(a)),
        Entity::Fragment(f) => f.atoms.iter_mut().filter(|a| gone(&a.is)).for_each(|a| a.is = None),
        _ => return false,
    }
    true
}
