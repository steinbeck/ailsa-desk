//! The report: what is claimed, what it rests on, what speaks against it, and how it was found. The interface shows it, the
//! PDF prints it; both get exactly this.

use super::signals::{self, Case, Paths, Position, kind_of, position_name, positions, reach};
use crate::app::App;
use crate::candidates::Candidate;
use crate::checks::{self, Check};
use crate::engines;
use desk_core::exec::Refusal;
use desk_core::journal::EntryKind;
use desk_core::model::{
    Actor, AiRun, AiState, Atom, Bond, Conclusion, ConclusionKind, EngineRun, Fragment, FragmentUse, Id, Judgement,
    Link, LinkKind, LinkStatus, Lookup, NeighbourRule, Origin, Peak, Review, ReviewVerdict, SearchOutcome, Spectrum,
    Statement, Verdict,
};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// A sentence with what it rests on: peaks, correlations, atoms, searches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Claim {
    pub text: Text,
    pub refs: Vec<Id>,
}

impl Claim {
    pub fn new(text: Text, refs: Vec<Id>) -> Self {
        Self { text, refs }
    }
}

impl From<&Statement> for Claim {
    fn from(s: &Statement) -> Self {
        Self { text: Text::same(s.text.clone()), refs: s.refs.clone() }
    }
}

/// What the report says at its head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Headline {
    Proposal,
    Undecided,
    NothingFits,
    NotEnoughData,
    /// Nobody has drawn a conclusion; the structure shown is the first of the list and nothing more.
    NotConcluded,
    /// Nobody has drawn a conclusion; the structure shown is the one the opened file came with.
    FromFile,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Report {
    pub title: String,
    pub remarks: String,
    /// RFC 3339, UTC.
    pub made_at: String,
    /// Step of the record the report describes.
    #[ts(type = "number")]
    pub step: u64,
    pub formula: String,
    pub formula_origin: Option<Origin>,
    pub charge: i8,
    pub solvent: Option<String>,
    /// Rings and double bonds; may be half a number for an impossible formula.
    pub unsaturation: Option<f64>,
    pub mass: Option<MassLine>,

    pub headline: Headline,
    pub conclusion: Option<Id>,
    pub concluded_by: Option<Origin>,
    pub structure: Option<Candidate>,
    /// Place of the structure in the ranking and number of all candidates.
    pub place: Option<[u32; 2]>,
    /// The search behind it listed everything that fits.
    pub complete: Option<bool>,
    /// The structure comes from the search that follows every change, not from one kept in the record.
    pub along: bool,
    /// Entries were changed after the search the structure comes from.
    pub outdated: bool,
    pub support: Vec<Claim>,
    pub open: Vec<Claim>,
    /// Facts about the result that the app itself states, objections first. Those the conclusion already names are left out.
    pub checks: Vec<Check>,
    /// Mean deviation that right structures of this size usually stay below.
    pub usual_mean: Option<f64>,
    /// Carbons outside the usual range that right structures of this size often have.
    pub usual_outside: Option<u32>,
    pub rival: Option<Rival>,
    pub reviews: Vec<ReviewPart>,
    pub judgements: Vec<JudgementPart>,

    pub positions: Vec<Position>,
    pub correlations: Vec<Correlation>,
    pub assumptions: Vec<Assumption>,
    pub spectra: Vec<SpectrumPart>,
    pub searches: Vec<SearchPart>,
    /// Whether anybody could know a compound from the database before the conclusion; none without a conclusion.
    pub known_compounds: Option<Claim>,
    /// Steps of the record by who took them.
    pub shares: Vec<Share>,
    pub ai: Vec<AiPart>,
    pub programs: Vec<Program>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MassLine {
    pub ion: String,
    pub measured: f64,
    /// Without the electrons the ion lacks, or with those it has gained; none if the ion is not understood.
    pub calculated: Option<f64>,
    pub ppm: Option<f64>,
}

/// The candidate that comes closest to the structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Rival {
    pub candidate: Candidate,
    /// Correlations that are longer in one of the two than they may be.
    pub separated_by: Vec<Separation>,
    /// Carbon whose shift separates the two best, with the deviation here and there.
    pub shift: Option<ShiftSeparation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Separation {
    pub link: Id,
    pub name: String,
    pub status: LinkStatus,
    /// Bonds between the nuclei in the structure and in its rival.
    pub here: u8,
    pub there: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ShiftSeparation {
    pub atom: Id,
    pub observed: f64,
    pub here: f64,
    pub there: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ReviewPart {
    pub id: Id,
    pub verdict: ReviewVerdict,
    pub findings: Vec<Claim>,
    pub by: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct JudgementPart {
    pub id: Id,
    pub smiles: String,
    pub key: String,
    pub verdict: Verdict,
    pub reason: String,
    pub by: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Correlation {
    pub id: Id,
    pub peak: Option<Id>,
    pub kind: LinkKind,
    /// Positions and shifts on both sides; several mean one of these.
    pub a: Vec<Side>,
    pub b: Vec<Side>,
    pub status: LinkStatus,
    pub reach: [u8; 2],
    pub snr: Option<f64>,
    /// Bonds between the nuclei in the structure of the report; the shortest where several atoms are possible.
    pub bonds: Option<u8>,
    /// Longer in the structure than it may be.
    pub violated: bool,
    pub basis: Text,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Side {
    pub atom: Id,
    pub name: String,
    pub shift: Option<f64>,
}

/// Something entered that no correlation says: a bond, a rule, a fragment, an open or decided question about an atom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Assumption {
    pub id: Id,
    pub text: Text,
    pub basis: Text,
    pub by: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SpectrumPart {
    pub id: Id,
    pub label: String,
    pub nuclei: Vec<String>,
    /// Frequency of the directly detected nucleus.
    pub mhz: Option<f64>,
    pub solvent: Option<String>,
    pub pulse_sequence: Option<String>,
    /// Processed in this app and not by the spectrometer.
    pub own: bool,
    pub peaks: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SearchPart {
    pub id: Id,
    pub engine: String,
    pub outcome: SearchOutcome,
    pub structures: u32,
    pub solutions: u32,
    pub combinations: u32,
    pub combinations_skipped: u32,
    /// Structures taken out by the check afterwards.
    pub removed: u32,
    pub long_range: u8,
    pub seconds: f64,
    pub manual_input: bool,
    /// The structure of the report comes from this search.
    pub basis: bool,
    pub by: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Share {
    pub who: Actor,
    pub steps: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct AiPart {
    pub id: Id,
    pub provider: String,
    pub model: String,
    pub strategy: String,
    pub reviewer: bool,
    pub state: AiState,
    pub cost_usd: Option<f64>,
    pub steps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Program {
    pub name: String,
    pub version: String,
    pub what_for: Text,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `0.93 / 163.11`: a correlation is known by its shifts, proton first as chemists read it.
fn name_of(correlation: &Correlation) -> String {
    let side = |s: &[Side]| {
        let mut shifts: Vec<String> = s.iter().filter_map(|s| Some(format!("{:.2}", s.shift?))).collect();
        shifts.dedup();
        shifts.join(" or ")
    };
    format!("{} / {}", side(&correlation.b), side(&correlation.a))
}

fn sides(state: &State, link: &Link) -> (Vec<Side>, Vec<Side>) {
    let peak = link.peak.as_ref().and_then(|p| state.get::<Peak>(p));
    let of = |id: &Id, proton: bool, dimension: usize| {
        let atom = state.get::<Atom>(id)?;
        let shift = if proton {
            // Of two different protons at one carbon the one that lies nearest to the peak.
            let at = peak.and_then(|p| p.at.get(dimension)).copied();
            let far = |s: &f64| at.map_or(0.0, |at| (s - at).abs());
            atom.proton_shifts.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b)))
        } else {
            atom.shift
        };
        Some(Side { atom: id.clone(), name: position_name(atom), shift })
    };
    let a = link.a.iter().filter_map(|id| of(id, link.kind == LinkKind::Cosy, 0)).collect();
    let b = link.b.iter().filter_map(|id| of(id, true, 1)).collect();
    (a, b)
}

fn correlations(case: &Case) -> Vec<Correlation> {
    let state = &case.state;
    let paths = case.chosen.as_ref().map(Paths::of);
    let mut out: Vec<Correlation> = state
        .all::<Link>()
        .map(|link| {
            let (a, b) = sides(state, link);
            let limits = reach(link);
            let bonds = paths.as_ref().and_then(|p| p.shortest(link));
            Correlation {
                id: link.id.clone(),
                peak: link.peak.clone(),
                kind: link.kind,
                a,
                b,
                status: link.status,
                reach: limits,
                snr: signals::snr(state, link),
                bonds,
                violated: link.status != LinkStatus::Rejected && bonds.is_some_and(|n| n > limits[1]),
                basis: link.basis.clone(),
                origin: link.origin.clone(),
            }
        })
        .collect();
    let first = |s: &[Side]| s.first().and_then(|s| s.shift).unwrap_or(f64::NEG_INFINITY);
    out.sort_by(|x, y| {
        x.kind.cmp(&y.kind).then(first(&y.b).total_cmp(&first(&x.b))).then(first(&y.a).total_cmp(&first(&x.a)))
    });
    out
}

fn rival(case: &Case, correlations: &[Correlation]) -> Option<Rival> {
    let chosen = case.chosen.as_ref()?;
    // The best of the others: the second, or the first if another one was chosen.
    let other = case.list.as_ref()?.items.iter().find(|c| c.key != chosen.key)?;
    let theirs = Paths::of(other);
    let state = &case.state;
    let separated_by = correlations
        .iter()
        .filter(|c| c.status != LinkStatus::Rejected && c.kind != LinkKind::OneBond)
        .filter_map(|c| {
            let link = state.get::<Link>(&c.id)?;
            let there = theirs.shortest(link)?;
            let here = c.bonds?;
            let usual = c.reach[1];
            // Both short enough says nothing; both too long by the same number neither.
            (here != there && (here > usual || there > usual)).then(|| Separation {
                link: c.id.clone(),
                name: name_of(c),
                status: c.status,
                here,
                there,
            })
        })
        .collect();
    let shift = chosen
        .atoms
        .iter()
        .filter_map(|a| {
            let id = a.id.clone()?;
            let b = other.atoms.iter().find(|b| b.id.as_ref() == Some(&id))?;
            Some(ShiftSeparation { atom: id, observed: a.observed?, here: a.deviation?, there: b.deviation? })
        })
        .max_by(|x, y| (x.here.abs() - x.there.abs()).abs().total_cmp(&(y.here.abs() - y.there.abs()).abs()));
    Some(Rival { candidate: other.clone(), separated_by, shift })
}

fn assumptions(state: &State) -> Vec<Assumption> {
    let shown = |id: &Id| match state.get::<Atom>(id) {
        Some(a) => match a.shift {
            Some(shift) => format!("{shift:.2}"),
            None => a.label.clone(),
        },
        None => id.to_string(),
    };
    let mut out = Vec::new();
    for bond in state.all::<Bond>() {
        out.push(Assumption {
            id: bond.id.clone(),
            text: text!("Bond between {} and {}", "Bindung zwischen {} und {}"; shown(&bond.a), shown(&bond.b)),
            basis: bond.basis.clone(),
            by: bond.origin.clone(),
        });
    }
    for rule in state.all::<NeighbourRule>() {
        let atoms = rule.atoms.iter().map(shown).collect::<Vec<_>>().join(", ");
        out.push(Assumption {
            id: rule.id.clone(),
            text: text!("Rule on the neighbours of {}", "Regel über die Nachbarn von {}"; atoms),
            basis: rule.basis.clone(),
            by: rule.origin.clone(),
        });
    }
    for fragment in state.all::<Fragment>().filter(|f| f.mode != FragmentUse::Off) {
        let text = match fragment.mode {
            FragmentUse::Forbidden => text!("Fragment “{}” excluded", "Fragment „{}“ ausgeschlossen"; fragment.name),
            _ => text!("Fragment “{}” required", "Fragment „{}“ verlangt"; fragment.name),
        };
        out.push(Assumption {
            id: fragment.id.clone(),
            text,
            basis: fragment.basis.clone(),
            by: fragment.origin.clone(),
        });
    }
    for atom in state.all::<Atom>() {
        // What the app proposed from the spectra stands in the table; what somebody decided is an assumption.
        if atom.hydrogens.origin.is_decision() {
            let h = atom.hydrogens.allowed.iter().map(u8::to_string).collect::<Vec<_>>();
            out.push(Assumption {
                id: atom.id.clone(),
                text: text!(
                    "{} carries {} hydrogens", "{} trägt {} Wasserstoffe"; shown(&atom.id), h.join("/")
                ),
                basis: atom.hydrogens.basis.clone(),
                by: atom.hydrogens.origin.clone(),
            });
        }
        if atom.hybrid.origin.is_decision() {
            let kinds = atom.hybrid.allowed.iter().map(|h| format!("{h:?}").to_lowercase()).collect::<Vec<_>>();
            out.push(Assumption {
                id: atom.id.clone(),
                text: text!("{} is {}", "{} ist {}"; shown(&atom.id), kinds.join("/")),
                basis: atom.hybrid.basis.clone(),
                by: atom.hybrid.origin.clone(),
            });
        }
    }
    let settings = state.search();
    if !settings.forbidden_rings.is_empty() {
        let sizes = settings.forbidden_rings.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        out.push(Assumption {
            id: settings.id.clone(),
            text: text!("No rings of size {}", "Keine Ringe der Größe {}"; sizes),
            basis: Text::default(),
            by: Origin::Human,
        });
    }
    out
}

fn spectra(state: &State) -> Vec<SpectrumPart> {
    let part = |s: &Spectrum| SpectrumPart {
        id: s.id.clone(),
        label: s.label.clone(),
        nuclei: s.axes.iter().filter_map(|a| a.nucleus.clone()).collect(),
        mhz: s.axes.last().and_then(|a| a.mhz),
        solvent: s.solvent.clone(),
        pulse_sequence: s.pulse_sequence.clone(),
        own: s.versions.get(s.shown as usize).is_some_and(|v| v.recipe.is_some()),
        peaks: count(state.all::<Peak>().filter(|p| p.spectrum == s.id).count()),
    };
    state.all::<Spectrum>().map(part).collect()
}

fn searches(case: &Case) -> Vec<SearchPart> {
    let part = |r: &EngineRun| SearchPart {
        id: r.id.clone(),
        engine: format!("{} {}", engines::title(&r.engine).0, r.engine_version),
        outcome: r.outcome,
        structures: r.structures,
        solutions: r.solutions,
        combinations: count(r.combinations.len()),
        combinations_skipped: r.combinations_skipped,
        removed: r.removed.iter().map(|x| x.count).sum(),
        long_range: r.settings.long_range,
        seconds: r.seconds,
        manual_input: r.manual_input,
        basis: case.run.as_ref().is_some_and(|b| b.id == r.id),
        by: r.origin.clone(),
    };
    case.state.all::<EngineRun>().map(part).collect()
}

/// Exact mass of the ion against the measured one.
fn mass_line(state: &State) -> Option<MassLine> {
    let sample = state.sample();
    let measured = sample.exact_mass?;
    let calculated = signals::calculated_ion(state).map(|c| c.0);
    Some(MassLine {
        ppm: calculated.map(|c| (measured.mz - c) / c * 1e6),
        ion: measured.ion,
        measured: measured.mz,
        calculated,
    })
}

/// A search among known compounds before the conclusion turns elucidation into recognition, so it has to be told.
fn known_compounds(state: &State, conclusion: &Id) -> Claim {
    let before: Vec<&Lookup> = state.all::<Lookup>().filter(|l| l.came_before(conclusion)).collect();
    if before.is_empty() {
        return Claim::new(
            text!(
                "No database of known compounds was consulted in this project before the conclusion.",
                "Vor dem Schluss wurde in diesem Projekt keine Datenbank bekannter Verbindungen befragt."
            ),
            Vec::new(),
        );
    }
    let mut names: Vec<&str> = before.iter().map(|l| l.database.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    Claim::new(
        text!(
            "Before this conclusion was drawn, the signals were compared with a database of known compounds ({}).",
            "Bevor dieser Schluss gezogen wurde, wurden die Signale mit einer Datenbank bekannter Verbindungen verglichen ({}).";
            names.join(", ")
        ),
        before.iter().map(|l| l.id.clone()).collect(),
    )
}

/// Puts the report together from the project as it is now.
pub fn report(app: &App) -> Result<(Report, Case), Refusal> {
    let case = signals::gather(app, None, signals::FOR_REPORT)?;
    let state = &case.state;
    let project = state.get::<desk_core::model::Project>(&"project".into());
    let sample = state.sample();
    let (step, shares) = app.with_desk(|desk| {
        let mut shares: BTreeMap<String, Share> = BTreeMap::new();
        for entry in desk.journal().entries().iter().filter(|e| e.kind == EntryKind::Do) {
            let who = match &entry.actor {
                Actor::Human => "0".to_owned(),
                Actor::Ai { run, model } => format!("1 {run} {model}"),
                Actor::App => continue,
            };
            shares.entry(who).or_insert_with(|| Share { who: entry.actor.clone(), steps: 0 }).steps += 1;
        }
        Ok((desk.journal().last_step(), shares.into_values().collect::<Vec<_>>()))
    })?;
    let conclusion: Option<&Conclusion> = case.conclusion.as_ref();
    let claims = |list: Option<&Vec<Statement>>| list.map(|l| l.iter().map(Claim::from).collect()).unwrap_or_default();
    let checks = match (&case.found, &case.list) {
        (Some((stored, outcome)), Some(ranked)) => {
            checks::list(app, state, &checks::Result { outcome: *outcome, stored, ranked })
        }
        _ => Vec::new(),
    };
    // Whoever drew the conclusion took over most of them as open points, in the language of the moment. Once is enough.
    let said: Vec<&str> =
        conclusion.iter().flat_map(|c| c.support.iter().chain(&c.open)).map(|s| s.text.trim()).collect();
    let checks: Vec<Check> =
        checks.into_iter().filter(|c| !said.contains(&c.text.en.trim()) && !said.contains(&c.text.de.trim())).collect();
    let correlations = correlations(&case);
    let place = case.chosen.as_ref().zip(case.list.as_ref()).map(|(c, l)| [c.rank, l.total]);
    // The structure from the file has a place only if the search found it as well.
    let place = place.filter(|p| p[0] > 0 || !case.from_file);
    let steps_of = |id: &Id| {
        shares.iter().filter(|s| matches!(&s.who, Actor::Ai { run, .. } if run == id.as_str())).map(|s| s.steps).sum()
    };
    let mut programs = vec![Program {
        name: "Ailsa-Desk".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        what_for: text!("everything not named here", "alles, was hier nicht genannt ist"),
    }];
    let mut used: Vec<(String, String)> =
        state.all::<EngineRun>().map(|r| (engines::title(&r.engine).0.into(), r.engine_version.clone())).collect();
    // The search that follows every change uses it as well, without a run of its own.
    if case.run.is_none() && case.found.is_some() {
        let (name, version) = engines::title(&state.search().engine);
        used.push((name.into(), version.into()));
    }
    used.sort();
    used.dedup();
    programs.extend(used.into_iter().map(|(name, version)| Program {
        name,
        version,
        what_for: text!("search for structures", "Suche nach Strukturen"),
    }));
    if let Some(predictor) = case.list.as_ref().and_then(|l| l.predictor.as_deref()) {
        let (name, version) = predictor.rsplit_once(' ').unwrap_or((predictor, ""));
        programs.push(Program {
            name: name.into(),
            version: version.into(),
            what_for: text!("prediction of ¹³C shifts", "Vorhersage der ¹³C-Verschiebungen"),
        });
    }
    let formula = case_engine::formula::Formula::parse(&sample.formula).ok();
    let report = Report {
        title: project.map(|p| p.title.clone()).unwrap_or_default(),
        remarks: project.map(|p| p.remarks.clone()).unwrap_or_default(),
        made_at: jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
        step,
        unsaturation: formula.map(|f| f64::from(f.unsaturation_doubled(i32::from(sample.charge))) / 2.0),
        formula: sample.formula.clone(),
        formula_origin: sample.formula_origin.clone(),
        charge: sample.charge,
        solvent: sample.solvent.clone(),
        mass: mass_line(state),
        headline: match conclusion.map(|c| c.kind) {
            Some(ConclusionKind::Proposal) => Headline::Proposal,
            Some(ConclusionKind::Undecided) => Headline::Undecided,
            Some(ConclusionKind::NothingFits) => Headline::NothingFits,
            Some(ConclusionKind::NotEnoughData) => Headline::NotEnoughData,
            None if case.from_file => Headline::FromFile,
            None => Headline::NotConcluded,
        },
        conclusion: conclusion.map(|c| c.id.clone()),
        concluded_by: conclusion.map(|c| c.origin.clone()),
        structure: case.chosen.clone(),
        place,
        complete: case.found.as_ref().map(|(_, outcome)| outcome.is_complete()),
        along: case.run.is_none(),
        outdated: case.outdated,
        support: claims(conclusion.map(|c| &c.support)),
        open: claims(conclusion.map(|c| &c.open)),
        checks,
        usual_mean: case.list.as_ref().and_then(|l| l.usual_mean),
        usual_outside: case.list.as_ref().and_then(|l| l.usual_outside),
        known_compounds: conclusion.map(|c| known_compounds(state, &c.id)),
        rival: rival(&case, &correlations),
        reviews: state
            .all::<Review>()
            .filter(|r| Some(&r.of) == conclusion.map(|c| &c.id))
            .map(|r| ReviewPart {
                id: r.id.clone(),
                verdict: r.verdict,
                findings: r.findings.iter().map(Claim::from).collect(),
                by: r.origin.clone(),
            })
            .collect(),
        judgements: state
            .all::<Judgement>()
            .map(|j| JudgementPart {
                id: j.id.clone(),
                smiles: j.smiles.clone(),
                key: j.key.clone(),
                verdict: j.verdict,
                reason: j.reason.clone(),
                by: j.origin.clone(),
            })
            .collect(),
        positions: positions(&case),
        correlations,
        assumptions: assumptions(state),
        spectra: spectra(state),
        searches: searches(&case),
        ai: state
            .all::<AiRun>()
            .map(|r| AiPart {
                id: r.id.clone(),
                provider: r.provider.clone(),
                model: r.model.clone(),
                strategy: r.strategy.clone(),
                reviewer: r.role == desk_core::model::AiRole::Reviewer,
                state: r.state.clone(),
                cost_usd: r.usage.cost_usd,
                steps: steps_of(&r.id),
            })
            .collect(),
        shares,
        programs,
    };
    Ok((report, case))
}

/// Kind of a position in words, for tables.
pub fn kinds(positions: &[Position]) -> Vec<String> {
    positions.iter().map(kind_of).collect()
}
