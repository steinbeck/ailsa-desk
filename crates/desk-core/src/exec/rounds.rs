//! Going back to the entries of an earlier search.

use super::{Done, Result};
use crate::model::{Atom, EngineRun, Entity, Id, Kind, Link, Note, Range};
use crate::state::{State, Transaction};
use crate::text;
use crate::text::Text;

/// What a search rests on. Peaks, spectra, the formula, notes and conclusions are not part of a round.
fn belongs(entity: &Entity) -> bool {
    matches!(entity.kind(), Kind::Atom | Kind::Link | Kind::Bond | Kind::Rule | Kind::Fragment | Kind::Search)
}

/// Makes atoms, correlations, bonds, rules, fragments and settings what they were in `then`.
pub fn restore(tx: &mut Transaction<'_>, then: &State, run: &EngineRun) -> Result {
    let now = tx.base();
    let gone: Vec<Id> =
        now.entities().filter(|e| belongs(e) && then.get_entity(e.id()).is_none()).map(|e| e.id().clone()).collect();
    for id in &gone {
        tx.remove(id);
    }
    for entity in then.entities().filter(|e| belongs(e)) {
        // A peak removed since then does not come back; what was taken from it does.
        let there = |peak: &Option<Id>| peak.clone().filter(|p| now.get_entity(p).is_some());
        match entity.as_ref() {
            Entity::Atom(a) => tx.put(Atom { peak: there(&a.peak), ..a.clone() }),
            Entity::Link(l) => tx.put(Link { peak: there(&l.peak), ..l.clone() }),
            other => tx.put(other.clone()),
        }
    }
    // What stays but was about something that did not exist then.
    for range in now.all::<Range>().filter(|r| r.atoms.iter().any(|a| gone.contains(a))) {
        let mut range = range.clone();
        range.atoms.retain(|a| !gone.contains(a));
        tx.put(range);
    }
    for note in now.all::<Note>().filter(|n| n.about.as_ref().is_some_and(|a| gone.contains(a))) {
        tx.put(Note { about: None, ..note.clone() });
    }
    let mut said = text!(
        "Back to the entries of search {} ({} ⟨structure|structures⟩)",
        "Zurück zu den Einträgen der Suche {} ({} ⟨Struktur|Strukturen⟩)";
        run.id, run.structures
    );
    if now.sample().formula != then.sample().formula {
        said = Text::new(
            format!("{}; the formula was another one then and stays as it is", said.en),
            format!("{}; die Summenformel war damals eine andere und bleibt, wie sie ist", said.de),
        );
    }
    Ok(Done::new(said))
}
