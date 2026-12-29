//! Carrying out commands: from a [`Command`] and a state to a set of changes.

pub(crate) mod atoms;
pub(crate) mod bonds;
mod conclude;
mod links;
mod misc;
pub(crate) mod rounds;
mod rules;
mod search;
mod signals;

pub use atoms::in_order;

pub use atoms::next_label;
pub use bonds::{named as bonds_named, next_charge, possible as possible_bonds, unusual as unusual_bonds};
pub use conclude::{consent as take_down_consent, which_one};
pub(crate) use links::describe as describe_link;
pub use misc::{free_label, kind_name, with_charge};
pub use rules::rule_sentence;

use crate::command::Command;
use crate::model::{Actor, Atom, Entity, Id, Origin, Stored};
use crate::state::{State, Transaction};
use crate::text;
use crate::text::Text;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why a command was not carried out. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Refusal {
    /// Stable, for programs: `not_found`, `invalid`, `not_allowed`.
    pub code: String,
    pub text: Text,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text.en)
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    pub fn invalid(text: Text) -> Self {
        Self { code: "invalid".into(), text }
    }

    pub fn not_found(id: &Id) -> Self {
        Self {
            code: "not_found".into(),
            text: text!("There is no {} in this project.", "{} gibt es in diesem Projekt nicht."; id),
        }
    }

    pub fn not_allowed(text: Text) -> Self {
        Self { code: "not_allowed".into(), text }
    }
}

/// What a command did.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub text: Text,
    /// Entities created, for the caller to refer to.
    pub created: Vec<Id>,
}

impl Done {
    pub fn new(text: Text) -> Self {
        Self { text, created: Vec::new() }
    }

    pub fn with(text: Text, created: Vec<Id>) -> Self {
        Self { text, created }
    }
}

pub type Result<T = Done, E = Refusal> = std::result::Result<T, E>;

/// Everything a handler needs besides the transaction.
pub(crate) struct Context<'a> {
    pub actor: &'a Actor,
    pub why: &'a str,
}

impl Context<'_> {
    fn origin(&self) -> Origin {
        Origin::of(self.actor)
    }
}

/// Carries out a command that needs nothing but the project itself. Commands that read spectra or start programs are
/// handled by [`crate::desk::Desk`], which ends up here for the resulting entities.
pub(crate) fn apply(tx: &mut Transaction<'_>, command: &Command, cx: &Context<'_>) -> Result {
    match command {
        Command::ProjectSet { title, remarks } => misc::project_set(tx, title, remarks),
        Command::SampleSet { formula, charge, solvent, exact_mass } => {
            misc::sample_set(tx, cx, formula, *charge, solvent, exact_mass)
        }
        Command::DataRemove { source } => misc::data_remove(tx, source),
        Command::SpectrumSetKind { spectrum, kind } => misc::set_kind(tx, cx, spectrum, *kind),
        Command::PeaksSetRole { peaks, role } => misc::set_role(tx, cx, peaks, *role),
        Command::PeaksRemove { peaks } => misc::remove_peaks(tx, peaks),
        Command::RangesRemove { ranges } => {
            misc::remove::<crate::model::Range>(tx, ranges, &text!("range", "Bereich"), &text!("ranges", "Bereiche"))
        }
        Command::RangesCalibrate { range, protons } => signals::calibrate(tx, cx, range, *protons),
        Command::SignalsAssign { signal, atoms } => signals::assign(tx, cx, signal, atoms),
        Command::NotesAdd { about, text } => misc::note_add(tx, cx, about, text),
        Command::NotesSet { note, text } => misc::note_set(tx, cx, note, text),

        Command::AtomsAdd { element, shift, hydrogens, hybrid, proton_shifts, peak } => {
            atoms::add(tx, cx, element, *shift, hydrogens, hybrid, proton_shifts, peak)
        }
        Command::AtomsSet { atom, shift, hydrogens, hybrid, charge, valence, proton_shifts } => {
            atoms::set(tx, cx, atom, *shift, hydrogens, hybrid, *charge, valence, proton_shifts)
        }
        Command::AtomsName { atom, label } => atoms::name(tx, atom, label),
        Command::AtomsRenumber {} => atoms::renumber(tx),
        Command::AtomsClearShift { atoms } => atoms::clear_shift(tx, cx, atoms),
        Command::AtomsSetEquivalents { atom, count } => atoms::set_equivalents(tx, cx, atom, *count),
        Command::AtomsRemove { atoms } => atoms::remove(tx, atoms),

        Command::LinksAdd { kind, a, b, status, reach } => links::add(tx, cx, *kind, a, b, *status, *reach),
        Command::LinksSet { links, status, a, b, reach } => links::set(tx, cx, links, *status, a, b, *reach),
        Command::LinksRemove { links } => misc::remove::<crate::model::Link>(
            tx,
            links,
            &text!("correlation", "Korrelation"),
            &text!("correlations", "Korrelationen"),
        ),

        Command::BondsAdd { a, b } => rules::bond_add(tx, cx, a, b),
        Command::BondsRemove { bonds } => {
            misc::remove::<crate::model::Bond>(tx, bonds, &text!("bond", "Bindung"), &text!("bonds", "Bindungen"))
        }
        Command::RulesAdd { atoms, count, n, of } => rules::rule_add(tx, cx, atoms, *count, *n, of),
        Command::RulesRemove { rules } => {
            misc::remove::<crate::model::NeighbourRule>(tx, rules, &text!("rule", "Regel"), &text!("rules", "Regeln"))
        }
        Command::FragmentsAdd { name, mode, atoms, bonds } => rules::fragment_add(tx, cx, name, *mode, atoms, bonds),
        Command::FragmentsSet { fragment, name, mode, atoms, bonds } => {
            rules::fragment_set(tx, cx, fragment, name, *mode, atoms, bonds)
        }
        Command::FragmentsRemove { fragments } => misc::remove::<crate::model::Fragment>(
            tx,
            fragments,
            &text!("fragment", "Fragment"),
            &text!("fragments", "Fragmente"),
        ),

        Command::SearchSet { .. } => search::set(tx, command),
        Command::SearchSetManualLsd { text } => search::set_manual(tx, text),
        Command::CandidatesJudge { key, verdict, reason } => conclude::judge(tx, cx, key, *verdict, reason),
        Command::ConclusionDeclare { kind, key, support, open, run } => {
            conclude::declare(tx, cx, *kind, (key.as_deref(), run.as_ref()), support, open)
        }
        Command::ConclusionWithdraw { conclusion } => conclude::withdraw(tx, conclusion),
        Command::ReviewRecord { conclusion, verdict, findings } => {
            conclude::review(tx, cx, conclusion, *verdict, findings)
        }
        Command::ConsentGive { recipient, address, kinds } => {
            // Without an app that keeps the mark it is a record and nothing more.
            conclude::consent(tx, (recipient, address), kinds, "", &|c| c.mark.is_empty())
        }
        Command::ConsentWithdraw { consent } => conclude::consent_withdraw(tx, consent),

        other => Err(Refusal::not_allowed(text!(
            "“{}” cannot be carried out here.",
            "„{}“ lässt sich hier nicht ausführen.";
            other.name()
        ))),
    }
}

pub(crate) fn find<T: Stored>(tx: &Transaction<'_>, id: &Id) -> Result<T> {
    tx.get::<T>(id).cloned().ok_or_else(|| Refusal::not_found(id))
}

/// `C7`, `C7 and C9`, `C7, C9 and 3 more`: labels of atoms for a sentence.
pub(crate) fn labels(tx: &Transaction<'_>, ids: &[Id]) -> Text {
    let names: Vec<String> =
        ids.iter().map(|id| tx.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone())).collect();
    list(&names)
}

/// `1 peak`, `3 peaks`.
pub(crate) fn counted(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

pub(crate) fn list(names: &[String]) -> Text {
    match names {
        [] => text!("nothing", "nichts"),
        [one] => Text::new(one, one),
        [a, b] => text!("{} and {}", "{} und {}"; a, b),
        [a, b, c] => text!("{}, {} and {}", "{}, {} und {}"; a, b, c),
        [a, b, rest @ ..] => text!("{}, {} and {} more", "{}, {} und {} weitere"; a, b, rest.len()),
    }
}

/// True if something else names this entity: a correlation, a rule, a note.
fn is_mentioned(tx: &Transaction<'_>, id: &Id) -> bool {
    tx.base().entities().any(|e| tx.exists(e.id()) && crate::refs::refers_to(e, id))
}

/// Removes entities together with everything that would point to nothing without them.
pub fn remove_with_dependants(tx: &mut Transaction<'_>, base: &State, ids: &[Id]) -> usize {
    let mut open: Vec<Id> = ids.to_vec();
    let mut removed = 0;
    while let Some(id) = open.pop() {
        if !tx.exists(&id) {
            continue;
        }
        tx.remove(&id);
        removed += 1;
        for entity in base.entities() {
            if tx.exists(entity.id()) && crate::refs::refers_to(entity, &id) {
                match entity.as_ref() {
                    // These survive with one pointer less.
                    Entity::Atom(a) if a.peak.as_ref() == Some(&id) => {
                        let mut atom = tx.get::<Atom>(&a.id).cloned().unwrap_or_else(|| a.clone());
                        atom.peak = None;
                        tx.put(atom);
                    }
                    Entity::Link(l) => {
                        if let Some(link) = links::without(tx, &l.id, &id) {
                            tx.put(link);
                        } else {
                            open.push(l.id.clone());
                        }
                    }
                    Entity::Range(r) if r.spectrum != id => {
                        if let Some(mut range) = tx.get::<crate::model::Range>(&r.id).cloned() {
                            range.atoms.retain(|a| *a != id);
                            tx.put(range);
                        }
                    }
                    Entity::Fragment(f) => {
                        if let Some(mut fragment) = tx.get::<crate::model::Fragment>(&f.id).cloned() {
                            for atom in &mut fragment.atoms {
                                if atom.is.as_ref() == Some(&id) {
                                    atom.is = None;
                                }
                            }
                            tx.put(fragment);
                        }
                    }
                    other => open.push(other.id().clone()),
                }
            }
        }
    }
    removed
}
