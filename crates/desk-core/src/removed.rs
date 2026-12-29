//! What a person removed stays removed: an AI brings back neither a signal nor an atom at the same place unasked.
//!
//! What is new has a new id, so it is recognised by where it is. A single command is refused like any other against a decision,
//! see [`crate::guard`]; a command that makes many things leaves these out and names them.

use crate::command::Command;
use crate::exec::{self, kind_name};
use crate::guard::{decided_against, is_own_history};
use crate::journal::{Entry, EntryKind, Journal};
use crate::model::{Actor, Atom, Entity, Id, Link, LinkKind, Peak, Spectrum};
use crate::state::{Change, State, Transaction};
use crate::text;
use crate::text::{Text, ppm};
use std::collections::{HashMap, HashSet};

/// Carbons closer than this are taken for the same one, as in the proposal of atoms.
const SAME_ATOM: f64 = 0.1;
/// Cross-peaks closer than this are taken for the same one, as in the proposals: along 13C or 15N, and along 1H.
const SAME_ROW: f64 = 0.25;
const SAME_COLUMN: f64 = 0.012;
/// So many points of an axis apart two maxima count as one, as in the search for signals.
const POINTS: f64 = 2.5;
/// More names than this nobody reads.
const MOST: usize = 6;

/// True for a step in which a person removed something on purpose. A routine that a person starts replaces its earlier
/// proposals, and that says nothing about them.
pub(crate) fn on_purpose(journal: &Journal, entry: &Entry) -> bool {
    entry.actor == Actor::Human
        && match entry.kind {
            EntryKind::Do => entry.command.known().is_none_or(|c| {
                matches!(
                    c,
                    Command::PeaksRemove { .. }
                        | Command::AtomsRemove { .. }
                        | Command::AtomsSetEquivalents { .. }
                        | Command::LinksRemove { .. }
                        | Command::BondsRemove { .. }
                        | Command::RulesRemove { .. }
                        | Command::FragmentsRemove { .. }
                )
            }),
            // Taking back a step of an AI is an objection to what it brought.
            _ => !is_own_history(journal, entry),
        }
}

/// Something with a place: a signal, or an atom with a shift. Signals stand where they would without referencing.
#[derive(Clone)]
struct Place<'a> {
    what: Entity,
    entry: &'a Entry,
}

/// The places people emptied and nobody filled since with their consent.
pub(crate) struct Emptied<'a> {
    places: Vec<Place<'a>>,
    state: &'a State,
}

fn has_place(entity: &Entity) -> bool {
    match entity {
        Entity::Peak(_) => true,
        Entity::Atom(a) => a.shift.is_some(),
        _ => false,
    }
}

type References = HashMap<Id, Vec<f64>>;

fn unreferenced(entity: &Entity, references: &References) -> Entity {
    let mut entity = entity.clone();
    if let Entity::Peak(peak) = &mut entity
        && let Some(offsets) = references.get(&peak.spectrum)
    {
        for (at, offset) in peak.at.iter_mut().zip(offsets) {
            *at -= offset;
        }
    }
    entity
}

/// The offsets of the spectra a list of changes sets.
fn take_references(references: &mut References, changes: &[Change]) {
    for change in changes {
        if let Some(Entity::Spectrum(s)) = change.after.as_deref() {
            references.insert(s.id.clone(), s.reference.clone());
        }
    }
}

/// By how much a new reference moved the atoms of an element.
fn moved_by(changes: &[Change], element: &str) -> Option<f64> {
    let referenced = changes.iter().any(|c| match (c.before.as_deref(), c.after.as_deref()) {
        (Some(Entity::Spectrum(b)), Some(Entity::Spectrum(a))) => b.reference != a.reference,
        _ => false,
    });
    referenced.then(|| {
        changes.iter().find_map(|c| match (c.before.as_deref(), c.after.as_deref()) {
            (Some(Entity::Atom(b)), Some(Entity::Atom(a))) if a.element == element => Some(a.shift? - b.shift?),
            _ => None,
        })
    })?
}

/// Within this distance two signals of a spectrum are one.
fn tolerance(spectrum: &Spectrum, peak: &Peak, dimension: usize) -> f64 {
    let Some(axis) = spectrum.axes.get(dimension) else { return 0.0 };
    let span = (axis.last - axis.first).abs();
    if axis.unit == "m/z" {
        // Lines of a mass spectrum differ by far less than the mean distance of its points.
        return span * 1e-6;
    }
    let points = POINTS * span / (axis.size.max(2) - 1) as f64;
    let shape = match (spectrum.axes.len(), axis.nucleus.as_deref()) {
        (1, _) => peak.width_hz.zip(axis.mhz).map_or(0.0, |(hz, mhz)| hz / mhz.max(1.0)),
        (_, Some("1H")) => SAME_COLUMN,
        _ => SAME_ROW,
    };
    points.max(shape)
}

impl<'a> Emptied<'a> {
    pub(crate) fn read(journal: &'a Journal, void: &HashSet<u64>, state: &'a State) -> Self {
        let mut all = Self { places: Vec::new(), state };
        let mut references = References::new();
        for entry in journal.entries() {
            // Steps that no longer hold count for nothing, and neither does the act of taking back or repeating a step of one's own.
            let counts = entry.actor != Actor::App && !void.contains(&entry.step) && !is_own_history(journal, entry);
            if counts && on_purpose(journal, entry) {
                let gone = entry.changes.iter().filter(|c| c.after.is_none()).filter_map(|c| c.before.as_deref());
                let gone = gone.filter(|e| has_place(e));
                all.places.extend(gone.map(|e| Place { what: unreferenced(e, &references), entry }));
            }
            for place in &mut all.places {
                if let Entity::Atom(atom) = &mut place.what
                    && let (Some(shift), Some(by)) = (&mut atom.shift, moved_by(&entry.changes, &atom.element))
                {
                    *shift += by;
                }
            }
            take_references(&mut references, &entry.changes);
            if counts && (entry.actor == Actor::Human || entry.agreed) && !all.places.is_empty() {
                for change in &entry.changes {
                    if let Some(new) = change.after.as_deref().filter(|e| has_place(e))
                        && moved_by(&entry.changes, element_of(new)).is_none()
                    {
                        let new = unreferenced(new, &references);
                        let was = change.before.as_deref().map(|b| unreferenced(b, &references));
                        let state = all.state;
                        all.places.retain(|p| {
                            !same_place(state, &p.what, &new)
                                || was.as_ref().is_some_and(|w| same_place(state, &p.what, w))
                        });
                    }
                }
            }
        }
        all
    }

    /// The step in which a person emptied the place something is put at. `changes` is the whole step it belongs to.
    pub(crate) fn step(&self, change: &Change, changes: &[Change]) -> Option<&'a Entry> {
        let new = change.after.as_deref().filter(|e| has_place(e))?;
        if self.places.is_empty() || moved_by(changes, element_of(new)).is_some() {
            return None;
        }
        let mut references = References::new();
        for spectrum in self.state.all::<Spectrum>() {
            references.insert(spectrum.id.clone(), spectrum.reference.clone());
        }
        let was = change.before.as_deref().map(|b| unreferenced(b, &references));
        take_references(&mut references, changes);
        let new = unreferenced(new, &references);
        let place = self.places.iter().rev().find(|p| same_place(self.state, &p.what, &new))?;
        // It was there before, so nothing is brought back.
        (!was.is_some_and(|w| same_place(self.state, &place.what, &w))).then_some(place.entry)
    }
}

fn element_of(entity: &Entity) -> &str {
    if let Entity::Atom(a) = entity { &a.element } else { "" }
}

fn same_place(state: &State, one: &Entity, other: &Entity) -> bool {
    match (one, other) {
        (Entity::Peak(a), Entity::Peak(b)) if a.spectrum == b.spectrum && a.at.len() == b.at.len() => {
            let Some(spectrum) = state.get::<Spectrum>(&a.spectrum) else { return false };
            a.at.iter().zip(&b.at).enumerate().all(|(d, (x, y))| (x - y).abs() <= tolerance(spectrum, a, d))
        }
        (Entity::Atom(a), Entity::Atom(b)) => {
            a.element == b.element && a.shift.zip(b.shift).is_some_and(|(x, y)| (x - y).abs() < SAME_ATOM)
        }
        _ => false,
    }
}

/// True for commands that make many things at once. What a person removed is left out of them instead of refusing them.
pub(crate) fn makes_many(command: &Command) -> bool {
    matches!(command, Command::PeaksPick { .. } | Command::AtomsPropose {} | Command::LinksPropose { .. })
}

fn is_same_link(one: &Link, other: &Link) -> bool {
    one.kind == other.kind
        && ((one.a == other.a && one.b == other.b)
            || (one.kind == LinkKind::Cosy && one.a == other.b && one.b == other.a))
}

/// Takes out of a transaction what would bring back something a person removed or set aside, with everything new that rests on
/// it. Says what was left out; empty if nothing was.
pub(crate) fn leave_out(tx: &mut Transaction<'_>, journal: &Journal, void: &HashSet<u64>) -> Text {
    let base = tx.base();
    let emptied = Emptied::read(journal, void, base);
    let new = tx.new_entities();
    let mut gone: HashSet<Id> = HashSet::new();
    let mut names: Vec<Text> = Vec::new();
    for entity in &new {
        let change = Change { id: entity.id().clone(), before: None, after: Some(entity.clone()) };
        if emptied.step(&change, std::slice::from_ref(&change)).is_some() {
            gone.insert(change.id);
            names.push(name(base, entity));
        }
    }
    // Links the person removed, whatever status they would have now, and those they decided against.
    let removed: Vec<&Link> = journal
        .entries()
        .iter()
        .filter(|e| !void.contains(&e.step) && on_purpose(journal, e))
        .flat_map(|e| &e.changes)
        .filter(|c| c.after.is_none())
        .filter_map(|c| if let Some(Entity::Link(l)) = c.before.as_deref() { Some(l) } else { None })
        .collect();
    let mut loose: HashSet<Id> = HashSet::new();
    for entity in &new {
        let Entity::Link(link) = entity.as_ref() else { continue };
        let against = decided_against(journal, void, base, link).is_some()
            || (removed.iter().any(|r| is_same_link(r, link)) && !base.all::<Link>().any(|l| is_same_link(l, link)));
        let mut rest = link.clone();
        rest.a.retain(|id| !gone.contains(id));
        rest.b.retain(|id| !gone.contains(id));
        let without_peak = link.peak.as_ref().is_some_and(|p| gone.contains(p));
        if against && !without_peak {
            names.push(exec::describe_link(tx, link));
        }
        if against || without_peak || rest.a.is_empty() || rest.b.is_empty() {
            loose.extend(link.peak.clone());
            tx.remove(&link.id);
        } else if rest != *link {
            tx.put(rest);
        }
    }
    // A new cross-peak nothing refers to any more was only there for its link.
    let still: HashSet<Id> = tx.all::<Link>().into_iter().filter_map(|l| l.peak.clone()).collect();
    gone.extend(loose.into_iter().filter(|p| base.get_entity(p).is_none() && !still.contains(p)));
    for id in &gone {
        tx.remove(id);
    }
    if names.is_empty() {
        return Text::default();
    }
    single_again(tx);
    let n = names.len();
    let list = |pick: fn(&Text) -> &str| names.iter().take(MOST).map(pick).collect::<Vec<_>>().join(", ");
    let (en, de) = (list(|t| &t.en), list(|t| &t.de));
    let more = n.saturating_sub(MOST);
    let (and_en, and_de) =
        if more > 0 { (format!(" and {more} more"), format!(" und {more} weitere")) } else { Default::default() };
    Text::new(
        format!("{n} of these left out, because a person removed them before: {en}{and_en}"),
        format!("{n} davon ausgelassen, weil ein Mensch sie vorher entfernt hat: {de}{and_de}"),
    )
}

/// An atom that was to be one of several equivalent ones and is left alone stands for itself.
fn single_again(tx: &mut Transaction<'_>) {
    let mut groups: HashMap<String, Vec<Atom>> = HashMap::new();
    for atom in tx.all::<Atom>() {
        if let Some(group) = &atom.equivalent {
            groups.entry(group.clone()).or_default().push(atom.clone());
        }
    }
    for mut members in groups.into_values() {
        if let (Some(mut only), true) = (members.pop(), members.is_empty()) {
            only.equivalent = None;
            tx.put(only);
        }
    }
}

fn name(state: &State, entity: &Entity) -> Text {
    match entity {
        Entity::Peak(peak) => {
            let spectrum = state.get::<Spectrum>(&peak.spectrum).map_or("", |s| kind_name(s.kind));
            // Along the direct axis first, as people write a cross-peak.
            let at = peak.at.iter().rev().map(|x| ppm(*x)).collect::<Vec<_>>().join(" / ");
            Text::same(format!("{spectrum} {at}"))
        }
        Entity::Atom(atom) => {
            let shift = atom.shift.map(ppm).unwrap_or_default();
            text!("{} at {} ppm", "{} bei {} ppm"; atom.element, shift)
        }
        _ => Text::default(),
    }
}
