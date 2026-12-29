//! The report: what is claimed, what it rests on, what speaks against it, and how it was found. The interface shows it, the
//! PDF prints it; both get exactly this.

use super::inputs::{self, History};
use super::signals::{self, Case, Paths, Position, kind_of, position_name, positions, reach};
use crate::app::App;
use crate::candidates::Candidate;
use crate::checks::{self, Check};
use crate::engines;
use desk_core::exec::Refusal;
use desk_core::journal::EntryKind;
use desk_core::model::{
    Actor, AiRun, AiState, Atom, Conclusion, ConclusionKind, EngineRun, Id, Judgement, Link, LinkKind, LinkStatus,
    Lookup, Origin, Peak, Review, ReviewVerdict, SearchOutcome, Spectrum, Statement, Verdict,
};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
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
    /// Something was searched or concluded, but there is no search with these entries: no structure and no number can be given.
    pub no_search: bool,
    /// Entries were changed after the search the structure comes from.
    pub outdated: bool,
    /// Step of the conclusion if entries were changed after it. The report shows them as they were then.
    #[ts(type = "number | null")]
    pub changed_since: Option<u64>,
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
    /// The gravest verdict of a second AI on the conclusion; none if nobody has checked it.
    pub verdict: Option<ReviewVerdict>,
    pub judgements: Vec<JudgementPart>,

    pub positions: Vec<Position>,
    pub correlations: Vec<Correlation>,
    /// There was a search, kept or following every change.
    pub searched: bool,
    /// What the app chose or a file brought along, in whole sentences.
    pub given: Vec<Claim>,
    /// What a person or an AI entered, changed or confirmed.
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
    /// Longer in the structure than such correlations usually are, whether that was allowed or not.
    pub long: bool,
    /// Why the status is what it is, without the strength.
    pub basis: Text,
    /// Who chose the status last.
    pub origin: Origin,
    /// What the app or a file had proposed; none if somebody added the correlation.
    pub proposed: Option<LinkStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Side {
    pub atom: Id,
    pub name: String,
    pub shift: Option<f64>,
}

/// Something a person or an AI decided about what is searched: a bond, a rule, a fragment, a condition, a question about an atom,
/// the choice of a correlation.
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
fn name_of(a: &[Side], b: &[Side]) -> String {
    let side = |s: &[Side]| {
        let mut names: Vec<String> = s.iter().map(|s| s.shift.map_or_else(|| s.name.clone(), ppm)).collect();
        names.dedup();
        names.join(", ")
    };
    format!("{} / {}", side(b), side(a))
}

/// `HMBC 0.93 / 163.11`
pub fn correlation_name(state: &State, link: &Link) -> String {
    let (a, b) = sides(state, link);
    format!("{} {}", kind_name(link.kind), name_of(&a, &b))
}

pub fn kind_name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::OneBond => "HSQC",
        LinkKind::Hmbc => "HMBC",
        LinkKind::Cosy => "COSY",
    }
}

fn sides(state: &State, link: &Link) -> (Vec<Side>, Vec<Side>) {
    let ends = crate::ends::ends(state, link);
    let side = |ends: Vec<crate::ends::End>| {
        ends.into_iter()
            .filter_map(|e| Some((state.get::<Atom>(&e.atom)?, e)))
            .flat_map(|(atom, e)| {
                let shifts: Vec<Option<f64>> =
                    if e.shifts.is_empty() { vec![None] } else { e.shifts.into_iter().map(Some).collect() };
                shifts.into_iter().map(|shift| Side { atom: atom.id.clone(), name: position_name(state, atom), shift })
            })
            .collect()
    };
    (side(ends.a), side(ends.b))
}

/// The reason without the strength it often begins with; that has a column of its own.
/// The reason somebody gave, and what was measured.
fn reasons(link: &Link) -> Text {
    let (said, measured) = (without_noise(&link.basis), without_noise(&link.measured));
    if measured.is_empty() {
        return said;
    }
    Text::new(format!("{}; {}", said.en, measured.en), format!("{}; {}", said.de, measured.de))
}

fn without_noise(basis: &Text) -> Text {
    let cut = |words: &str, unit: &str| match words.split_once(unit) {
        Some((number, rest)) if number.trim().chars().all(|c| c.is_ascii_digit()) => {
            rest.trim_start_matches([',', ';', ' ']).to_owned()
        }
        _ => words.to_owned(),
    };
    Text::new(cut(&basis.en, "× noise"), cut(&basis.de, "× Rauschen"))
}

fn correlations(case: &Case, history: &History) -> Vec<Correlation> {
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
                long: bonds.is_some_and(|n| n > signals::usual_reach(link.kind)[1]),
                basis: reasons(link),
                origin: link.origin.clone(),
                proposed: history.proposed(&link.id).map(|p| p.status),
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
    let other = case.list.as_ref()?.items.iter().find(|c| !c.same(chosen))?;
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
                name: name_of(&c.a, &c.b),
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

/// A sentence of the conclusion stays as it was declared. If an atom in it has another name by now, that is said behind it.
fn with_later_names(text: Text, renamed: &[(String, String)]) -> Text {
    let (_, used) = signals::in_new_names(&text.en, renamed);
    if used.is_empty() {
        return text;
    }
    let list = |now: &str| used.iter().map(|(was, is)| format!("{was} {now} {is}")).collect::<Vec<_>>().join(", ");
    let (en, de) = (list("is now"), list("heißt jetzt"));
    Text::new(format!("{} (Renamed since: {en}.)", text.en), format!("{} (Inzwischen umbenannt: {de}.)", text.de))
}

/// Puts the report together from the project as it is now.
pub fn report(app: &App) -> Result<(Report, Case), Refusal> {
    let case = signals::gather(app, None, signals::FOR_REPORT)?;
    let changed_since = case.changed_since;
    let state = &case.state;
    let project = state.get::<desk_core::model::Project>(&"project".into());
    let sample = state.sample();
    let (step, shares, history) = app.with_desk(|desk| {
        let mut shares: BTreeMap<String, Share> = BTreeMap::new();
        for entry in desk.journal().entries().iter().filter(|e| e.kind == EntryKind::Do) {
            let who = match &entry.actor {
                Actor::Human => "0".to_owned(),
                Actor::Ai { run, model } => format!("1 {run} {model}"),
                Actor::App => continue,
            };
            shares.entry(who).or_insert_with(|| Share { who: entry.actor.clone(), steps: 0 }).steps += 1;
        }
        let until = changed_since.unwrap_or(u64::MAX);
        let history = History::of(desk.journal().entries().iter().take_while(|e| e.step <= until));
        Ok((desk.journal().last_step(), shares.into_values().collect::<Vec<_>>(), history))
    })?;
    let conclusion: Option<&Conclusion> = case.conclusion.as_ref();
    // Sentences the app offered are there in both languages; what somebody wrote stays in theirs.
    let both = conclusion.map(|c| c.both.as_slice()).unwrap_or_default();
    let claim = |s: &Statement| {
        let text = both.iter().find(|t| t.en == s.text || t.de == s.text).cloned();
        let text = text.unwrap_or_else(|| Text::same(&s.text));
        Claim { text: with_later_names(text, &case.renamed), refs: s.refs.clone() }
    };
    let claims = |list: Option<&Vec<Statement>>| list.map(|l| l.iter().map(claim).collect()).unwrap_or_default();
    let about = conclusion.and_then(Conclusion::structure);
    let checks = match (&case.found, &case.list) {
        (Some((stored, outcome)), Some(ranked)) => {
            checks::list(app, state, &checks::Result { outcome: *outcome, stored, ranked, about: about.as_deref() })
        }
        _ => Vec::new(),
    };
    // Whoever drew the conclusion took over most of them as open points, in the language of the moment. Once is enough.
    let statements = conclusion.iter().flat_map(|c| c.support.iter().chain(&c.open));
    let said: Vec<String> = statements.map(|s| signals::in_new_names(s.text.trim(), &case.renamed).0).collect();
    let taken_over = |c: &Check| said.iter().any(|s| s == c.text.en.trim() || s == c.text.de.trim());
    let checks: Vec<Check> = checks.into_iter().filter(|c| !taken_over(c)).collect();
    let mut given = inputs::given(&case, &history);
    if case.protons_moved != 0.0 && conclusion.is_some() {
        let by = desk_core::text::fixed(case.protons_moved.abs(), 3);
        let by = format!("{}{by}", if case.protons_moved < 0.0 { "−" } else { "+" });
        given.push(Claim::new(
            text!(
                "The proton shifts were referenced anew after the conclusion, by {by} ppm. Its sentences give the earlier ones.",
                "Die Verschiebungen der Protonen wurden nach dem Schluss neu referenziert, um {by} ppm. Seine Sätze nennen die früheren."
            ),
            vec![],
        ));
    }
    let correlations = correlations(&case, &history);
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
        along: case.run.is_none() && case.found.is_some(),
        no_search: case.found.is_none() && (conclusion.is_some() || state.all::<EngineRun>().next().is_some()),
        outdated: case.outdated,
        changed_since,
        support: claims(conclusion.map(|c| &c.support)),
        open: claims(conclusion.map(|c| &c.open)),
        checks,
        usual_mean: case.list.as_ref().and_then(|l| l.usual_mean),
        usual_outside: case.list.as_ref().and_then(|l| l.usual_outside),
        known_compounds: conclusion.map(|c| known_compounds(state, &c.id)),
        rival: rival(&case, &correlations),
        verdict: state.all::<Review>().filter(|r| Some(&r.of) == conclusion.map(|c| &c.id)).map(|r| r.verdict).max(),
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
        searched: case.found.is_some(),
        given,
        assumptions: inputs::decisions(&case, &history),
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
