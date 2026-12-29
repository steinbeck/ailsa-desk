//! What report, journal text, tables and records have in common: the structure they speak of, its atoms with their
//! signals, and the correlations with their length in that structure.

use crate::app::App;
use crate::candidates::{self, Candidate, CandidateList};
use crate::search::{CANDIDATES, LiveState, StoredCandidates};
use case_engine::formula::Formula;
use case_engine::mass::Ion;
use desk_core::exec::Refusal;
use desk_core::journal::Entry;
use desk_core::model::{
    Atom, Conclusion, EngineRun, Entity, Id, Kind, Link, LinkKind, LinkStatus, Peak, Range, RunState, SearchOutcome,
    Spectrum, SpectrumKind,
};
use desk_core::problem_of::pose;
use desk_core::state::{Change, State};
use serde::{Deserialize, Serialize};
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
    pub trouble: Option<desk_core::text::Text>,
    /// The structure spoken of: the proposed one, without a conclusion the one the opened file came with, otherwise the first
    /// of the list.
    pub chosen: Option<Candidate>,
    /// It came with the opened file; no search has found it.
    pub from_file: bool,
}

/// What a conclusion was drawn from. Whoever changes any of it later changes the case, not what was concluded.
const SETTLED: [Kind; 8] =
    [Kind::Atom, Kind::Link, Kind::Bond, Kind::Rule, Kind::Fragment, Kind::Search, Kind::Peak, Kind::Range];

/// The case as a report has to show it: with the entries the standing conclusion was drawn from. If they were changed since, the
/// step of the conclusion is returned as well. Searches, reviews and judgements that came later belong to it.
pub fn as_concluded(app: &App) -> Result<(Case, Option<u64>), Refusal> {
    let now = app.state()?;
    let Some(conclusion) = now.all::<Conclusion>().filter(|c| !c.withdrawn).last().cloned() else {
        return Ok((gather(app, None, FOR_REPORT)?, None));
    };
    let drawn = app.with_desk(|desk| {
        let made = |e: &&Entry| e.changes.iter().any(|c| c.id == conclusion.id && c.before.is_none());
        let step = desk.journal().entries().iter().rfind(made).map(|e| e.step);
        Ok(step.map(|s| (s, desk.journal().state_at(s))))
    })?;
    let Some((step, then)) = drawn else { return Ok((gather(app, None, FOR_REPORT)?, None)) };
    let settled = |e: &Entity| {
        // Another formula is another case; an exact mass added later only supports it.
        let other_formula = || {
            let (a, b) = (then.sample(), now.sample());
            (a.formula, a.charge) != (b.formula, b.charge)
        };
        SETTLED.contains(&e.kind()) || (e.kind() == Kind::Sample && other_formula())
    };
    let back: Vec<Change> = then
        .entities()
        .chain(now.entities().filter(|e| then.get_entity(e.id()).is_none()))
        .filter(|e| settled(e))
        .map(|e| Change {
            id: e.id().clone(),
            before: now.get_entity(e.id()).cloned(),
            after: then.get_entity(e.id()).cloned(),
        })
        .filter(|c| c.before != c.after)
        .collect();
    if back.is_empty() {
        return Ok((gather(app, None, FOR_REPORT)?, None));
    }
    let state = now.imagined(&back).map_or(now, Arc::new);
    Ok((gather_from(app, state, None, FOR_REPORT)?, Some(step)))
}

/// Gathers everything. `key` asks for a certain candidate, `most` is the number of candidates listed.
pub fn gather(app: &App, key: Option<&str>, most: usize) -> Result<Case, Refusal> {
    gather_from(app, app.state()?, key, most)
}

fn gather_from(app: &App, state: Arc<State>, key: Option<&str>, most: usize) -> Result<Case, Refusal> {
    let conclusion = state.all::<Conclusion>().filter(|c| !c.withdrawn).last().cloned();
    let ranked = |c: &Conclusion| {
        let ranking = state.get::<desk_core::model::Ranking>(c.ranking.as_ref()?)?;
        state.get::<EngineRun>(&ranking.run).cloned()
    };
    let last = || state.all::<EngineRun>().filter(|r| r.state == RunState::Done && r.structures > 0).last().cloned();
    // A search whose atoms are gone says nothing about this project any more; only a conclusion keeps it.
    let still_here = |r: &EngineRun| {
        let bytes = app.with_desk(|desk| Ok(desk.store().artefact(r.id.as_str(), CANDIDATES)?)).ok().flatten();
        let stored = bytes.and_then(|b| serde_json::from_slice::<StoredCandidates>(&b).ok());
        stored.is_none_or(|s| s.atoms.iter().all(|id| state.get::<Atom>(id).is_some()))
    };
    let run = conclusion.as_ref().and_then(ranked).or_else(|| last().filter(still_here));
    let fingerprint = pose(&state).fingerprint();
    let outdated = run.as_ref().is_some_and(|r| r.problem != fingerprint);
    let live = app.live.now();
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
        // Nothing concluded and the entries have changed: what follows every change is nearer to the truth.
        (Some(_), Some((name, stored, outcome))) if outdated && conclusion.is_none() => {
            (take(&name, stored, outcome), None)
        }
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
    let wanted = key.or(conclusion.as_ref().and_then(|c| c.key.as_deref()));
    let chosen = list.as_ref().and_then(|l| match wanted {
        Some(key) => l.items.iter().find(|c| c.key == key),
        None => l.items.first(),
    });
    let mut chosen = chosen.cloned();
    let mut trouble = trouble;
    let mut from_file = false;
    if wanted.is_none() {
        match super::original::structure(app, &state) {
            Ok(None) => {}
            Ok(Some(mut own)) => {
                // Its place in the list, if the search found it as well.
                own.rank = list.as_ref().and_then(|l| l.items.iter().find(|c| c.key == own.key)).map_or(0, |c| c.rank);
                (chosen, from_file) = (Some(own), true);
            }
            // Another structure must not take its place.
            Err(refusal) => (chosen, trouble) = (None, Some(refusal.text)),
        }
    }
    let outdated = outdated && run.is_some();
    Ok(Case { conclusion, outdated, chosen, from_file, list, found, trouble, run, state })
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
        let others: Vec<(&Id, &Id)> = pairs.iter().copied().filter(|(a, b)| a != b).collect();
        let pairs = if others.is_empty() { pairs } else { others };
        pairs.into_iter().filter_map(|(a, b)| self.span(link.kind, a, b)).min()
    }
}

/// Bonds between the coupled nuclei that count as usual.
pub fn usual_reach(kind: LinkKind) -> [u8; 2] {
    match kind {
        LinkKind::OneBond => [1, 1],
        LinkKind::Hmbc => [2, 3],
        LinkKind::Cosy => [3, 3],
    }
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

/// `C7` is position 7; other elements keep their symbol.
pub fn position_name(atom: &Atom) -> String {
    let digits = atom.label.strip_prefix(&atom.element).filter(|_| atom.element == "C").unwrap_or(&atom.label);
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

/// All positions, numbered as in the structure.
pub fn positions(case: &Case) -> Vec<Position> {
    let state = &case.state;
    let paths = case.chosen.as_ref().map(Paths::of);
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
    let name_of = |id: &Id| {
        let group = groups.iter().find(|g| g.iter().any(|a| a.id == *id))?;
        Some(group_name(group))
    };
    let ranges: Vec<&Range> = match proton_spectrum(state) {
        Some(spectrum) => state.all::<Range>().filter(|r| r.spectrum == spectrum.id).collect(),
        None => Vec::new(),
    };
    let inside = |r: &Range, shift: f64| shift >= r.from.min(r.to) - 0.005 && shift <= r.from.max(r.to) + 0.005;
    let mut out: Vec<Position> = groups
        .iter()
        .map(|group| {
            let atom = group[0];
            let mine: Vec<Id> = group.iter().map(|a| a.id.clone()).collect();
            let protons = atom.proton_shifts.iter().map(|shift| {
                let named = ranges.iter().find(|r| r.atoms.iter().any(|a| mine.contains(a)) && inside(r, *shift));
                let range = named.or_else(|| ranges.iter().find(|r| inside(r, *shift)));
                // How many different signals lie in the stretch, this one included.
                let shared = range.map_or(0, |r| {
                    let all = groups.iter().flat_map(|g| g[0].proton_shifts.iter().map(move |s| (g[0].id.clone(), *s)));
                    all.filter(|(_, s)| inside(r, *s)).count()
                });
                let multiplet = range.filter(|_| shared == 1).and_then(|r| r.multiplet.as_ref());
                ProtonSignal {
                    listed: *shift,
                    shift: multiplet.map_or(*shift, |m| m.shift),
                    pattern: multiplet.map(|m| m.pattern.clone()),
                    couplings: multiplet.map(|m| m.couplings.clone()).unwrap_or_default(),
                    overlapped: shared > 1,
                    range: range.map(|r| r.id.clone()),
                }
            });
            let partners = |kind: LinkKind| partners(state, kind, &mine, paths.as_ref(), &name_of);
            let ((hmbc, hmbc_unsure), (cosy, cosy_unsure)) = (partners(LinkKind::Hmbc), partners(LinkKind::Cosy));
            let fit = case.chosen.as_ref().and_then(|c| c.atoms.iter().find(|a| a.id.as_ref() == Some(&atom.id)));
            Position {
                name: group_name(group),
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

fn group_name(group: &[&Atom]) -> String {
    sorted_names(group.iter().map(|a| position_name(a))).join(", ")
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

/// A signal of the 1H spectrum as journals want it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Multiplet {
    pub shift: f64,
    /// Limits, high shift first; written for multiplets that cannot be resolved.
    pub from: f64,
    pub to: f64,
    pub pattern: Option<String>,
    pub couplings: Vec<f64>,
    /// Integral as measured, in protons.
    pub protons: Option<f64>,
    pub positions: Vec<String>,
    pub range: Option<Id>,
}

/// The integrated stretches of the 1H spectrum from high to low shift; without any, the shifts of the atom list.
pub fn multiplets(state: &State, positions: &[Position]) -> Vec<Multiplet> {
    let spectrum = proton_spectrum(state).map(|s| s.id.clone());
    let mut out: Vec<Multiplet> = state
        .all::<Range>()
        .filter(|r| Some(&r.spectrum) == spectrum.as_ref())
        .map(|r| {
            let (from, to) = (r.from.max(r.to), r.from.min(r.to));
            let here = positions.iter().filter(|p| {
                let named = p.atoms.iter().any(|a| r.atoms.contains(a));
                named || (r.atoms.is_empty() && p.protons.iter().any(|h| h.range.as_ref() == Some(&r.id)))
            });
            Multiplet {
                shift: r.multiplet.as_ref().map_or((from + to) / 2.0, |m| m.shift),
                from,
                to,
                pattern: r.multiplet.as_ref().map(|m| m.pattern.clone()),
                couplings: r.multiplet.as_ref().map(|m| m.couplings.clone()).unwrap_or_default(),
                protons: r.protons,
                positions: sorted_names(here.map(|p| p.name.clone())),
                range: Some(r.id.clone()),
            }
        })
        .collect();
    if out.is_empty() {
        for p in positions {
            let one = (p.protons.len() == 1).then(|| p.hydrogens.first().copied()).flatten();
            for h in &p.protons {
                let protons = one.map_or(1.0, f64::from) * p.atoms.len() as f64;
                // Different protons in one place are one signal of the list.
                if let Some(same) = out.iter_mut().find(|m| (m.shift - h.shift).abs() < 0.005) {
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
                    range: None,
                });
            }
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
