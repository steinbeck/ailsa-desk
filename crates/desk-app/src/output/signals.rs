//! What report, journal text, tables and records have in common: the structure they speak of, its atoms with their
//! signals, and the correlations with their length in that structure.

use crate::app::App;
use crate::candidates::{self, Candidate, CandidateList};
use crate::search::{CANDIDATES, LiveState, StoredCandidates};
use case_engine::formula::Formula;
use case_engine::mass::Ion;
use desk_core::exec::Refusal;
use desk_core::journal::Entry;
use desk_core::model::named::Named;
use desk_core::model::{
    Atom, Conclusion, EngineRun, Entity, Id, Kind, Link, LinkKind, LinkStatus, Peak, Range, Ranking, SearchOutcome,
    Spectrum, SpectrumKind,
};
use desk_core::problem_of::{pose, present_runs, ranking_of, same_entries};
use desk_core::state::{Change, State};
use desk_core::text;
use desk_core::text::{Text, ppm};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use ts_rs::TS;

/// Candidates looked at for the report; the total number is known anyway.
pub const FOR_REPORT: usize = crate::checks::LOOKED_AT;

/// The state of the case that is reported.
pub struct Case {
    pub state: Arc<State>,
    /// The conclusion that counts, if one was declared and not withdrawn.
    pub conclusion: Option<Conclusion>,
    /// Search the candidates come from; none for the search that follows every change.
    pub run: Option<EngineRun>,
    /// Something was changed after this search.
    pub outdated: bool,
    pub list: Option<Arc<CandidateList>>,
    /// The structures as the engine gave them, and how the search ended.
    pub found: Option<(Arc<StoredCandidates>, SearchOutcome)>,
    /// Why there are no candidates or no ranking.
    pub trouble: Option<Text>,
    /// The structure spoken of: the proposed one, without a conclusion the one the opened file came with, otherwise the first
    /// of the list.
    pub chosen: Option<Candidate>,
    /// It came with the opened file; no search has found it.
    pub from_file: bool,
    /// Step of the conclusion, if entries were changed since. The entries here are those of then.
    pub changed_since: Option<u64>,
    /// Atoms with another name than at the time of the conclusion, whose sentences use the earlier one: both names.
    pub renamed: Vec<(String, String)>,
    /// How far the shifts of the protons have moved since with a new reference, in ppm.
    pub protons_moved: f64,
}

impl Case {
    /// For whoever takes something from this case, if there are later entries than it holds.
    pub fn later(&self) -> Option<Text> {
        self.changed_since.map(|_| {
            text!(
                "Entries were changed after the conclusion was drawn. Here they stand as they were then. To use the later ones, draw the conclusion again.",
                "Nach dem Schluss wurden Einträge geändert. Hier stehen sie so, wie sie damals waren. Für die späteren zieh den Schluss noch einmal."
            )
        })
    }
}

/// What a conclusion was drawn from. Whoever changes any of it later changes the case, not what was concluded. Integrals, the peaks
/// of the 1H spectrum, names, notes and other spectra are not among it: no structure follows from them, and a text for journals
/// asks for them when the conclusion is long drawn.
const SETTLED: [Kind; 7] = [Kind::Atom, Kind::Link, Kind::Bond, Kind::Rule, Kind::Fragment, Kind::Search, Kind::Peak];

/// What an entry says, without its name, who made it, for what reason and what was measured for it.
fn said(state: &State, entity: Option<&Entity>) -> Option<Value> {
    fn bare(value: &mut Value) {
        if let Value::Object(map) = value {
            for name in ["origin", "basis", "measured"] {
                map.remove(name);
            }
            map.values_mut().for_each(bare);
        }
    }
    let entity = entity?;
    let mut value = serde_json::to_value(entity).ok()?;
    bare(&mut value);
    if let (Entity::Atom(atom), Value::Object(map)) = (entity, &mut value) {
        map.retain(|field, _| field != "label" && field != "named");
        // Equivalent atoms share a word that changes with their numbers. What counts is which atoms they are.
        let together = state.all::<Atom>().filter(|a| atom.equivalent.is_some() && a.equivalent == atom.equivalent);
        map.insert("equivalent".into(), together.map(|a| a.id.to_string()).collect::<Vec<_>>().into());
    }
    Some(value)
}

/// Equal but for the last digits, which a new reference leaves behind.
fn alike(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || x.as_f64().zip(y.as_f64()).is_some_and(|(x, y)| near(x, y)),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(x, y)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, x)| y.get(k).is_some_and(|y| alike(x, y)))
        }
        _ => a == b,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// How far the axes were moved by a new reference between two states, as far as the entries of then have to follow. Shifts of
/// protons do, because stretches and lines of the 1H spectrum are those of today, and nothing is concluded from their absolute
/// place. A carbon whose shift has moved is another matter: the order of the candidates rests on it.
struct Moved {
    axes: BTreeMap<(Id, usize), f64>,
    /// What the shifts of the protons in the atom list went along with.
    protons: f64,
}

impl Moved {
    fn between(then: &State, now: &State) -> Self {
        let both: Vec<(&Atom, &Atom)> = then.all::<Atom>().filter_map(|a| Some((a, now.get::<Atom>(&a.id)?))).collect();
        let carbons: Vec<f64> = both.iter().filter_map(|(a, b)| Some(b.shift? - a.shift?)).collect();
        let mut axes = BTreeMap::new();
        let mut of_protons = vec![0.0];
        for (was, is) in then.all::<Spectrum>().filter_map(|s| Some((s, now.get::<Spectrum>(&s.id)?))) {
            for (i, (a, b)) in was.reference.iter().zip(&is.reference).enumerate() {
                let by = b - a;
                let proton = is.axes.get(i).is_some_and(|x| x.nucleus.as_deref() == Some("1H"));
                if near(by, 0.0) || (!proton && carbons.iter().any(|c| near(*c, by))) {
                    continue;
                }
                axes.insert((is.id.clone(), i), by);
                if proton {
                    of_protons.push(by);
                }
            }
        }
        // The spectra can be moved together, and the atoms with them, or one alone.
        let went = |by: f64| {
            let pairs = both.iter().flat_map(|(a, b)| a.proton_shifts.iter().zip(&b.proton_shifts));
            pairs.filter(|(a, b)| near(*b - *a, by)).count()
        };
        let protons = of_protons.into_iter().rev().max_by_key(|by| went(*by)).unwrap_or_default();
        Self { axes, protons }
    }

    /// An entry of then, at its place on the axes of today.
    fn follow(&self, entity: &mut Entity) {
        match entity {
            Entity::Atom(a) => a.proton_shifts.iter_mut().for_each(|s| *s += self.protons),
            Entity::Peak(p) => {
                for (i, at) in p.at.iter_mut().enumerate() {
                    *at += self.axes.get(&(p.spectrum.clone(), i)).copied().unwrap_or_default();
                }
            }
            _ => {}
        }
    }
}

/// The standing conclusion's step, the entries it was drawn from, and those of today.
struct Concluded {
    step: u64,
    then: State,
    now: Arc<State>,
}

impl Concluded {
    fn of(app: &App) -> Result<Option<Self>, Refusal> {
        let now = app.state()?;
        let Some(conclusion) = now.all::<Conclusion>().filter(|c| !c.withdrawn).last().cloned() else {
            return Ok(None);
        };
        app.with_desk(|desk| {
            let made = |e: &&Entry| e.changes.iter().any(|c| c.id == conclusion.id && c.before.is_none());
            let step = desk.journal().entries().iter().rfind(made).map(|e| e.step);
            Ok(step.map(|step| Self { step, then: desk.journal().state_at(step), now }))
        })
    }

    fn settled(&self, e: &Entity) -> bool {
        match e {
            // Another formula is another case; an exact mass added later only supports it.
            Entity::Sample(_) => {
                let (a, b) = (self.then.sample(), self.now.sample());
                (a.formula, a.charge) != (b.formula, b.charge)
            }
            // Lines of the 1H spectrum come with the integrals, bands and masses with other spectra.
            Entity::Peak(p) => {
                let spectrum = self.now.get::<Spectrum>(&p.spectrum).or_else(|| self.then.get(&p.spectrum));
                spectrum.is_none_or(|s| match s.axes.as_slice() {
                    [axis] => axis.nucleus.as_deref().is_some_and(|n| n != "1H"),
                    _ => true,
                })
            }
            _ => SETTLED.contains(&e.kind()),
        }
    }

    /// The case with the entries of the conclusion; none if they are still the same.
    fn put_back(&self) -> Option<Arc<State>> {
        let (then, now) = (&self.then, &self.now);
        let moved = Moved::between(then, now);
        let mut back: Vec<Change> = then
            .entities()
            .chain(now.entities().filter(|e| then.get_entity(e.id()).is_none()))
            .filter(|e| self.settled(e))
            .map(|e| {
                let mut after = then.get_entity(e.id()).cloned();
                if let Some(entity) = &mut after {
                    moved.follow(Arc::make_mut(entity));
                }
                Change { id: e.id().clone(), before: now.get_entity(e.id()).cloned(), after }
            })
            .filter(|c| c.before != c.after)
            .collect();
        // Who entered something and why is no part of what a structure follows from.
        let same = |c: &Change| match (said(now, c.before.as_deref()), said(then, c.after.as_deref())) {
            (Some(a), Some(b)) => alike(&a, &b),
            (a, b) => a == b,
        };
        if back.iter().all(same) {
            return None;
        }
        self.rename(&mut back);
        Some(now.imagined(&back).map_or_else(|| Arc::clone(now), Arc::new))
    }

    /// Names somebody gave since are kept, unless two atoms would then have the same. The numbers of the app belong to its list of
    /// atoms: with another list they can mean another atom.
    fn rename(&self, back: &mut [Change]) {
        let given = |a: &Atom| self.now.get::<Atom>(&a.id).filter(|n| n.named).map(|n| n.label.clone());
        let names = self.then.all::<Atom>().map(|a| given(a).unwrap_or_else(|| a.label.clone()));
        if names.collect::<BTreeSet<_>>().len() < self.then.all::<Atom>().count() {
            return;
        }
        for change in back {
            if let Some(entity) = &mut change.after
                && let Entity::Atom(atom) = Arc::make_mut(entity)
                && let Some(name) = given(atom)
            {
                (atom.label, atom.named) = (name, true);
            }
        }
    }
}

/// The step of the standing conclusion if the entries it was drawn from have changed since, and the case with those entries.
pub fn entries_then(app: &App) -> Result<Option<(u64, Arc<State>)>, Refusal> {
    Ok(Concluded::of(app)?.and_then(|c| Some((c.step, c.put_back()?))))
}

fn renamed(then: &State, now: &State) -> Vec<(String, String)> {
    let names = |a: &Atom| Some((a.label.clone(), now.get::<Atom>(&a.id)?.label.clone()));
    then.all::<Atom>().filter_map(names).filter(|(was, is)| was != is).collect()
}

/// A sentence from before with the names of today, and the names that were replaced in it.
pub fn in_new_names<'a>(text: &str, renamed: &'a [(String, String)]) -> (String, Vec<&'a (String, String)>) {
    let (mut out, mut used) = (String::new(), Vec::new());
    let inside = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '′');
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let begins = !out.chars().next_back().is_some_and(inside);
        let fits = |(was, _): &&(String, String)| {
            rest.strip_prefix(was.as_str()).is_some_and(|after| !after.chars().next().is_some_and(inside))
        };
        if begins && let Some(pair) = renamed.iter().filter(fits).max_by_key(|(was, _)| was.len()) {
            out += &pair.1;
            rest = &rest[pair.0.len()..];
            if !used.contains(&pair) {
                used.push(pair);
            }
        } else {
            out.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    (out, used)
}

/// The search a conclusion rests on. An older version wrote down a ranking only, and for a conclusion without a candidate whichever
/// was made last, or nothing. Then the search counts that was there with the same entries; a structure somebody named stays in the
/// search it was named from.
fn basis(app: &App, state: &State, c: &Conclusion) -> Result<Option<EngineRun>, Refusal> {
    let get = |id: &Id| state.get::<EngineRun>(id).cloned();
    if let Some(run) = &c.run {
        return Ok(get(run));
    }
    let step = app.with_desk(|desk| {
        let made = |e: &&Entry| e.changes.iter().any(|x| x.id == c.id && x.before.is_none());
        Ok(desk.journal().entries().iter().rfind(made).map_or(u64::MAX, |e| e.step))
    })?;
    let earlier: Vec<&EngineRun> = present_runs(state).into_iter().filter(|r| r.of_step < step).collect();
    let Some(name) = c.structure() else { return Ok(earlier.last().map(|r| (*r).clone())) };
    let has = |r: &&&EngineRun| ranking_of(state, &r.id).is_some_and(|k| k.best.iter().any(|b| b.is_called(&name)));
    let named = || get(&state.get::<Ranking>(c.ranking.as_ref()?)?.run);
    Ok(earlier.iter().rev().find(has).map(|r| (*r).clone()).or_else(named))
}

/// Gathers everything; the only way to a case, so that all outputs show the same entries. `key` asks for a certain candidate,
/// `most` is the number of candidates listed.
pub fn gather(app: &App, key: Option<&str>, most: usize) -> Result<Case, Refusal> {
    // The entries every output has to show: those the standing conclusion was drawn from, without one those of today. Searches,
    // reviews and judgements that came later belong to it.
    let concluded = Concluded::of(app)?;
    let then = concluded.as_ref().and_then(|c| Some((c.step, c.put_back()?)));
    let (state, changed_since) = match then {
        Some((step, state)) => (state, Some(step)),
        None => (app.state()?, None),
    };
    let protons_moved = concluded.as_ref().map_or(0.0, |c| Moved::between(&c.then, &c.now).protons);
    let renamed = concluded.map(|c| renamed(&c.then, &state)).unwrap_or_default();
    let conclusion = state.all::<Conclusion>().filter(|c| !c.withdrawn).last().cloned();
    let present = || present_runs(&state).into_iter().rfind(|r| r.structures > 0).cloned();
    let run = match &conclusion {
        Some(c) => basis(app, &state, c)?,
        None => present(),
    };
    let outdated = run.as_ref().is_some_and(|r| !same_entries(&state, r));
    // What follows every change is about the entries as they are. A conclusion rests on a search that was written down, or on none.
    let fingerprint = pose(&state).fingerprint();
    let live =
        app.live.now().filter(|(live, _)| live.problem == fingerprint && (conclusion.is_none() || key.is_some()));
    let mut found = None;
    let mut take = |name: &str, stored: Arc<StoredCandidates>, outcome: SearchOutcome| {
        let list = candidates::list(app, name, &stored, &state, most);
        found = Some((stored, outcome));
        Some(list)
    };
    let live = live.map(|(live, stored)| {
        let outcome = match live.state {
            LiveState::Done { outcome, .. } => outcome,
            _ => SearchOutcome::NotRun,
        };
        (live.problem, stored, outcome)
    });
    let (list, run) = match (&run, live) {
        (Some(r), _) => {
            let bytes = app.with_desk(|desk| Ok(desk.store().artefact(r.id.as_str(), CANDIDATES)?))?;
            let stored = bytes.and_then(|b| serde_json::from_slice::<StoredCandidates>(&b).ok());
            (stored.and_then(|s| take(r.id.as_str(), Arc::new(s), r.outcome)), run)
        }
        (None, Some((name, stored, outcome))) => (take(&name, stored, outcome), None),
        (None, None) => (None, None),
    };
    let (list, trouble) = match list {
        Some(Ok(list)) => {
            let trouble = list.unranked.clone();
            (Some(list), trouble)
        }
        Some(Err(refusal)) => (None, Some(refusal.text)),
        None => (None, None),
    };
    let concluded = conclusion.as_ref().and_then(Conclusion::structure);
    let wanted = key.or(concluded.as_deref());
    let chosen = match (&list, wanted) {
        (Some(l), Some(name)) => crate::candidates::find(&l.items, name)?,
        (Some(l), None) => l.items.first(),
        (None, _) => None,
    };
    let mut chosen = chosen.cloned();
    let mut trouble = trouble;
    let mut from_file = false;
    if wanted.is_none() && conclusion.is_none() {
        match super::original::structure(app, &state) {
            Ok(None) => {}
            Ok(Some(mut own)) => {
                // Its place in the list, if the search found it as well.
                own.rank = list.as_ref().and_then(|l| l.items.iter().find(|c| c.same(&own))).map_or(0, |c| c.rank);
                (chosen, from_file) = (Some(own), true);
            }
            // Another structure must not take its place.
            Err(refusal) => (chosen, trouble) = (None, Some(refusal.text)),
        }
    }
    let outdated = outdated && run.is_some();
    Ok(Case {
        conclusion,
        outdated,
        chosen,
        from_file,
        list,
        found,
        trouble,
        run,
        state,
        changed_since,
        renamed,
        protons_moved,
    })
}

/// Number of bonds between the atoms of a structure.
pub struct Paths {
    place: BTreeMap<Id, usize>,
    steps: Vec<Vec<Option<u8>>>,
}

impl Paths {
    pub fn of(candidate: &Candidate) -> Self {
        let n = candidate.atoms.len();
        let mut near = vec![Vec::new(); n];
        for bond in &candidate.bonds {
            let (a, b) = (bond.a as usize, bond.b as usize);
            if a < n && b < n {
                near[a].push(b);
                near[b].push(a);
            }
        }
        let steps = (0..n)
            .map(|start| {
                let mut found = vec![None; n];
                found[start] = Some(0u8);
                let mut open = VecDeque::from([start]);
                while let Some(i) = open.pop_front() {
                    let next = found[i].map(|s| s.saturating_add(1));
                    for j in &near[i] {
                        if found[*j].is_none() {
                            found[*j] = next;
                            open.push_back(*j);
                        }
                    }
                }
                found
            })
            .collect();
        let place = candidate.atoms.iter().enumerate().filter_map(|(i, a)| Some((a.id.clone()?, i))).collect();
        Self { place, steps }
    }

    fn between(&self, a: &Id, b: &Id) -> Option<u8> {
        *self.steps.get(*self.place.get(a)?)?.get(*self.place.get(b)?)?
    }

    /// Bonds between the coupled nuclei: from an atom to a proton on another one, or between two protons.
    pub fn span(&self, kind: LinkKind, a: &Id, b: &Id) -> Option<u8> {
        let hydrogens = match kind {
            LinkKind::OneBond | LinkKind::Hmbc => 1,
            LinkKind::Cosy => 2,
        };
        self.between(a, b).map(|n| n.saturating_add(hydrogens))
    }

    /// The shortest way a correlation can mean. An atom and its own proton count only if nothing else is possible.
    pub fn shortest(&self, link: &Link) -> Option<u8> {
        let pairs: Vec<(&Id, &Id)> = link.a.iter().flat_map(|a| link.b.iter().map(move |b| (a, b))).collect();
        // Between equivalent atoms an HSQC peak means each with its own proton, not one with that of the other.
        let own = link.kind == LinkKind::OneBond;
        let others: Vec<(&Id, &Id)> = pairs.iter().copied().filter(|(a, b)| (a == b) == own).collect();
        let pairs = if others.is_empty() { pairs } else { others };
        pairs.into_iter().filter_map(|(a, b)| self.span(link.kind, a, b)).min()
    }
}

/// Bonds between the coupled nuclei that count as usual.
pub fn usual_reach(kind: LinkKind) -> [u8; 2] {
    kind.usual_reach()
}

/// Usual reach of a correlation, or the one stated for it.
pub fn reach(link: &Link) -> [u8; 2] {
    link.reach.unwrap_or(usual_reach(link.kind))
}

/// A proton signal of an atom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProtonSignal {
    /// From the 1H spectrum where the signal was analysed; journals want this one.
    pub shift: f64,
    /// As it stands in the list of atoms. Pictures, correlations and doubts name the proton by it.
    pub listed: f64,
    /// `d`, `dd`, `m`; none if the signal was not analysed or lies below another one.
    pub pattern: Option<String>,
    pub couplings: Vec<f64>,
    /// Other protons lie in the same stretch, so pattern and integral are not those of this one.
    pub overlapped: bool,
    pub range: Option<Id>,
}

/// One position of the structure with everything measured for it. Equivalent atoms share a line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Position {
    pub atoms: Vec<Id>,
    /// Number in the structure: `7`, `O1`.
    pub name: String,
    pub element: String,
    pub shift: Option<f64>,
    pub peak: Option<Id>,
    /// Hydrogens; more than one value while this is open.
    pub hydrogens: Vec<u8>,
    /// `sp2`, or `sp2/sp3` while this is open.
    pub hybrid: String,
    pub protons: Vec<ProtonSignal>,
    /// Positions of the carbons that the protons here correlate with in the HMBC. Those that could also belong to other
    /// protons stand in the second list.
    pub hmbc: Vec<String>,
    pub hmbc_unsure: Vec<String>,
    pub cosy: Vec<String>,
    pub cosy_unsure: Vec<String>,
    pub predicted: Option<f64>,
    pub deviation: Option<f64>,
    pub outside: bool,
    pub uncertain: bool,
}

/// `C7` is position 7; other elements keep their symbol. `C-3a` is position 3a, unless another atom is that already: while somebody
/// renames one after the other, `C-5` and `C5` can be there at once.
pub fn position_name(state: &State, atom: &Atom) -> String {
    let digits = atom.label.strip_prefix(&atom.element).filter(|_| atom.element == "C").unwrap_or(&atom.label);
    let taken = |d: &str| state.all::<Atom>().any(|a| a.label.strip_prefix(&atom.element) == Some(d));
    let plain = |d: &&str| d.starts_with(|c: char| c.is_ascii_digit()) && !taken(d);
    let digits = digits.strip_prefix('-').filter(plain).unwrap_or(digits);
    digits.replace('\'', "′")
}

/// Order of positions: carbons by number, then the others.
pub(super) fn order(name: &str) -> (bool, String, u32, String) {
    let letters: String = name.chars().take_while(|c| c.is_alphabetic()).collect();
    let digits: String = name.chars().skip(letters.chars().count()).take_while(char::is_ascii_digit).collect();
    (!letters.is_empty(), letters, digits.parse().unwrap_or(u32::MAX), name.to_owned())
}

pub fn sorted_names(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let unique: BTreeSet<(bool, String, u32, String)> = names.into_iter().map(|n| order(&n)).collect();
    unique.into_iter().map(|n| n.3).collect()
}

/// `CH₂`, or the possibilities while it is open: `CH/CH₃`.
pub fn kind_of(position: &Position) -> String {
    let one = |h: &u8| match h {
        0 => position.element.clone(),
        1 => format!("{}H", position.element),
        n => format!("{}H{}", position.element, char::from_u32(0x2080 + u32::from((*n).min(9))).unwrap_or('?')),
    };
    position.hydrogens.iter().map(one).collect::<Vec<_>>().join("/")
}

pub fn proton_spectrum(state: &State) -> Option<&Spectrum> {
    state.all::<Spectrum>().find(|s| s.kind == SpectrumKind::Proton)
}

/// How far a signal of the atom list may lie outside of a stretch that belongs to it. The shift was read from a cross-peak, the
/// limits from the lines of the 1H spectrum.
pub const BESIDE: f64 = 0.02;
/// Widest gap between two stretches that are the lines of one signal: a doublet of 18 Hz at 300 MHz has its middle there.
const GAP: f64 = 0.05;

/// A stretch of the 1H spectrum with the signals in it. The only place that says which proton belongs to which integral, so that
/// lists and tables cannot disagree.
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    /// Limits, high shift first.
    pub from: f64,
    pub to: f64,
    /// Integral in protons.
    pub protons: Option<f64>,
    /// Pattern and couplings, if the stretch was analysed as a whole.
    pub multiplet: Option<desk_core::model::Multiplet>,
    /// More than one if the lines of a signal were integrated in parts.
    pub ranges: Vec<Id>,
    /// Signals of the atom list: the first of the equivalent atoms, and the shift there.
    pub signals: Vec<(Id, f64)>,
}

impl Stretch {
    /// The shift of a signal: the one measured here if nothing else lies here, otherwise that of the atom list. The middle of a
    /// stretch is the shift of nothing.
    pub fn shift_of(&self, listed: f64) -> f64 {
        match (&self.multiplet, self.signals.len()) {
            (Some(m), 1) => m.shift,
            _ => listed,
        }
    }

    pub fn overlapped(&self) -> bool {
        self.signals.len() > 1
    }
}

/// The integrated stretches of the 1H spectrum from high to low shift, with the signals of these groups of equivalent atoms.
fn stretches(state: &State, groups: &[Vec<&Atom>]) -> Vec<Stretch> {
    let Some(spectrum) = proton_spectrum(state) else { return Vec::new() };
    let mut found: Vec<(Stretch, Vec<Id>)> = state
        .all::<Range>()
        .filter(|r| r.spectrum == spectrum.id)
        .map(|r| {
            let stretch = Stretch {
                from: r.from.max(r.to),
                to: r.from.min(r.to),
                protons: r.protons,
                multiplet: r.multiplet.clone(),
                ranges: vec![r.id.clone()],
                signals: Vec::new(),
            };
            (stretch, r.atoms.clone())
        })
        .collect();
    found.sort_by(|a, b| b.0.from.total_cmp(&a.0.from));
    let signals = groups.iter().flat_map(|g| g[0].proton_shifts.iter().map(move |s| (g, *s)));
    for (group, shift) in signals {
        let away = |s: &Stretch| (s.to - shift).max(shift - s.from).max(0.0);
        // Where somebody said whose integral it is, that counts.
        let named = |names: &[Id]| group.iter().any(|a| names.contains(&a.id));
        let nearest = |all: &[(Stretch, Vec<Id>)], only_named: bool| {
            let fits =
                |(_, (s, names)): &(usize, &(Stretch, Vec<Id>))| away(s) <= BESIDE && (!only_named || named(names));
            let by_distance = |a: &(usize, &(Stretch, Vec<Id>)), b: &(usize, &(Stretch, Vec<Id>))| {
                away(&a.1.0).total_cmp(&away(&b.1.0))
            };
            all.iter().enumerate().filter(fits).min_by(by_distance).map(|(i, _)| i)
        };
        // In a gap between two stretches it is the middle of a signal whose lines were integrated one by one.
        let above = found.iter().rposition(|(s, _)| s.to > shift);
        if let Some(i) = above
            && let Some((below, _)) = found.get(i + 1)
            && below.from < shift
            && found[i].0.to - below.from <= GAP
            && found[i].0.signals.is_empty()
            && below.signals.is_empty()
        {
            let (below, names) = found.remove(i + 1);
            let (stretch, own) = &mut found[i];
            stretch.to = below.to;
            stretch.protons = stretch.protons.zip(below.protons).map(|(a, b)| a + b);
            stretch.multiplet = None;
            stretch.ranges.extend(below.ranges);
            own.extend(names);
        }
        if let Some(i) = nearest(&found, true).or_else(|| nearest(&found, false)) {
            found[i].0.signals.push((group[0].id.clone(), shift));
        }
    }
    found.into_iter().map(|f| f.0).collect()
}

/// Atoms by signal: equivalent ones together.
fn groups_of(state: &State) -> Vec<Vec<&Atom>> {
    let mut groups: Vec<Vec<&Atom>> = Vec::new();
    for atom in state.all::<Atom>() {
        let same = |g: &&mut Vec<&Atom>| {
            atom.equivalent.is_some() && g.first().is_some_and(|f| f.equivalent == atom.equivalent)
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.push(atom),
            None => groups.push(vec![atom]),
        }
    }
    groups
}

/// All positions, numbered as in the structure.
pub fn positions(case: &Case) -> Vec<Position> {
    let state = &case.state;
    let paths = case.chosen.as_ref().map(Paths::of);
    let groups = groups_of(state);
    let stretches = stretches(state, &groups);
    let name_of = |id: &Id| {
        let group = groups.iter().find(|g| g.iter().any(|a| a.id == *id))?;
        Some(group_name(state, group))
    };
    let mut out: Vec<Position> = groups
        .iter()
        .map(|group| {
            let atom = group[0];
            let mine: Vec<Id> = group.iter().map(|a| a.id.clone()).collect();
            let protons = atom.proton_shifts.iter().map(|shift| {
                let here = stretches.iter().find(|s| s.signals.iter().any(|(a, at)| *a == atom.id && at == shift));
                let alone = here.filter(|s| !s.overlapped()).and_then(|s| s.multiplet.as_ref());
                ProtonSignal {
                    listed: *shift,
                    shift: here.map_or(*shift, |s| s.shift_of(*shift)),
                    pattern: alone.map(|m| m.pattern.clone()),
                    couplings: alone.map(|m| m.couplings.clone()).unwrap_or_default(),
                    overlapped: here.is_some_and(Stretch::overlapped),
                    range: here.and_then(|s| s.ranges.first().cloned()),
                }
            });
            let partners = |kind: LinkKind| partners(state, kind, &mine, paths.as_ref(), &name_of);
            let ((hmbc, hmbc_unsure), (cosy, cosy_unsure)) = (partners(LinkKind::Hmbc), partners(LinkKind::Cosy));
            let fit = case.chosen.as_ref().and_then(|c| c.atoms.iter().find(|a| a.id.as_ref() == Some(&atom.id)));
            Position {
                name: group_name(state, group),
                element: atom.element.clone(),
                shift: atom.shift,
                peak: atom.peak.clone(),
                hydrogens: atom.hydrogens.allowed.clone(),
                hybrid: atom
                    .hybrid
                    .allowed
                    .iter()
                    .map(|h| format!("{h:?}").to_lowercase())
                    .collect::<Vec<_>>()
                    .join("/"),
                protons: protons.collect(),
                hmbc,
                hmbc_unsure,
                cosy,
                cosy_unsure,
                predicted: fit.and_then(|f| f.predicted),
                deviation: fit.and_then(|f| f.deviation),
                outside: fit.is_some_and(|f| f.outside),
                uncertain: fit.is_some_and(|f| f.uncertain),
                atoms: mine,
            }
        })
        .collect();
    out.sort_by_key(|p| order(&p.name));
    out
}

fn group_name(state: &State, group: &[&Atom]) -> String {
    sorted_names(group.iter().map(|a| position_name(state, a))).join(", ")
}

/// Partners of the protons at `mine` by the correlations in use: certain ones, and those that may belong to other protons.
///
/// Where several atoms are possible, those that lie too far away in the structure spoken of are left out.
fn partners(
    state: &State,
    kind: LinkKind,
    mine: &[Id],
    paths: Option<&Paths>,
    name_of: &impl Fn(&Id) -> Option<String>,
) -> (Vec<String>, Vec<String>) {
    let (mut sure, mut unsure) = (Vec::new(), Vec::new());
    for link in state.all::<Link>().filter(|l| l.kind == kind && l.status == LinkStatus::Used) {
        let most = reach(link)[1];
        let fits = |a: &Id, b: &Id| paths.and_then(|p| p.span(kind, a, b)).is_none_or(|n| n <= most);
        let pairs: Vec<(&Id, &Id)> = link.a.iter().flat_map(|a| link.b.iter().map(move |b| (a, b))).collect();
        let near: Vec<(&Id, &Id)> = pairs.iter().copied().filter(|(a, b)| a != b && fits(a, b)).collect();
        // Nothing fits: the violation is shown elsewhere, the measurement stays.
        let pairs = if near.is_empty() { pairs } else { near };
        let list = if pairs.len() == 1 { &mut sure } else { &mut unsure };
        for (a, b) in pairs {
            if mine.contains(b) {
                list.extend(name_of(a));
            }
            if kind == LinkKind::Cosy && mine.contains(a) {
                list.extend(name_of(b));
            }
        }
    }
    let sure = sorted_names(sure);
    let unsure = sorted_names(unsure).into_iter().filter(|n| !sure.contains(n)).collect();
    (sure, unsure)
}

/// A signal of the 1H spectrum as journals want it, or several that lie in one stretch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Multiplet {
    /// Shift of the signal, the same as in the table; for several the middle of the stretch, which is only there for the order.
    pub shift: f64,
    /// Limits, high shift first; written for multiplets that cannot be resolved and for several signals in one stretch.
    pub from: f64,
    pub to: f64,
    pub pattern: Option<String>,
    pub couplings: Vec<f64>,
    /// Integral as measured, in protons; from the atom list where nothing was integrated.
    pub protons: Option<f64>,
    pub positions: Vec<String>,
    pub ranges: Vec<Id>,
    /// The shifts in it, if there are several.
    pub overlapped: Vec<f64>,
}

impl Multiplet {
    /// Only its limits can be stated.
    pub fn is_wide(&self) -> bool {
        self.from - self.to > 0.015
            && match self.pattern.as_deref() {
                Some(pattern) => pattern == "m",
                // Neither analysed nor known from the atom list: nobody can say where in it the signal lies.
                None => self.positions.is_empty(),
            }
    }
}

/// The signals of the 1H spectrum from high to low shift: the integrated stretches, and what the atom list holds beside them.
pub fn multiplets(state: &State, positions: &[Position]) -> Vec<Multiplet> {
    let groups = groups_of(state);
    let stretches = stretches(state, &groups);
    let name_of = |id: &Id| positions.iter().find(|p| p.atoms.contains(id)).map(|p| p.name.clone());
    let mut out: Vec<Multiplet> = stretches
        .iter()
        .map(|s| {
            let several = s.overlapped();
            let known = s.multiplet.as_ref();
            Multiplet {
                shift: match s.signals.as_slice() {
                    [(_, listed)] => s.shift_of(*listed),
                    [] => known.map_or((s.from + s.to) / 2.0, |m| m.shift),
                    _ => (s.from + s.to) / 2.0,
                },
                from: s.from,
                to: s.to,
                // A pattern read off several signals together belongs to none of them.
                pattern: if several { Some("m".into()) } else { known.map(|m| m.pattern.clone()) },
                couplings: known.filter(|_| !several).map(|m| m.couplings.clone()).unwrap_or_default(),
                protons: s.protons,
                positions: sorted_names(s.signals.iter().filter_map(|(a, _)| name_of(a))),
                ranges: s.ranges.clone(),
                overlapped: if several { s.signals.iter().map(|x| x.1).collect() } else { Vec::new() },
            }
        })
        .collect();
    let covered =
        |atom: &Id, shift: f64| stretches.iter().any(|s| s.signals.iter().any(|(a, x)| a == atom && *x == shift));
    for p in positions {
        let one = (p.protons.len() == 1).then(|| p.hydrogens.first().copied()).flatten();
        for h in p.protons.iter().filter(|h| !p.atoms.first().is_some_and(|a| covered(a, h.listed))) {
            let protons = one.map_or(1.0, f64::from) * p.atoms.len() as f64;
            // Different protons that read the same are one signal of the list; the table has them with the same number.
            if let Some(same) = out.iter_mut().find(|m| m.ranges.is_empty() && ppm(m.shift) == ppm(h.shift)) {
                same.protons = same.protons.map(|n| n + protons);
                same.positions = sorted_names(same.positions.drain(..).chain([p.name.clone()]));
                continue;
            }
            out.push(Multiplet {
                shift: h.shift,
                from: h.shift,
                to: h.shift,
                pattern: None,
                couplings: Vec::new(),
                protons: Some(protons),
                positions: vec![p.name.clone()],
                ranges: Vec::new(),
                overlapped: Vec::new(),
            });
        }
    }
    out.sort_by(|a, b| b.shift.total_cmp(&a.shift));
    out
}

/// Height of a peak over the noise.
pub fn snr(state: &State, link: &Link) -> Option<f64> {
    state.get::<Peak>(link.peak.as_ref()?)?.snr
}

/// Mass-to-charge ratio and formula of the measured ion as they follow from the molecular formula.
pub fn calculated_ion(state: &State) -> Option<(f64, String)> {
    let sample = state.sample();
    let ion = Ion::parse(&sample.exact_mass?.ion).ok()?;
    let formula = Formula::parse(&sample.formula).ok()?;
    Some((ion.mz(formula.mass()), ion.formula(&formula)?))
}
