//! What has to be said beside a result: facts with place and next step, never a percentage of confidence.
//!
//! See `docs/PLAN.md`, section 4. The same list stands beside the candidates, in the report, and in what the AI and its
//! reviewer get. No entry in it is a confirmation: that nothing is listed only means that nothing was found.

use crate::app::App;
use crate::candidates::{Candidate, CandidateList};
use crate::search::StoredCandidates;
use case_engine::check::span;
use case_engine::graph::Structure;
use case_engine::insight::{compare, next_evidence, support};
use case_engine::problem::LinkKind as Kind;
use desk_core::model::{
    Atom, Conclusion, EngineRun, Id, Link, LinkStatus, Origin, Peak, PeakRole, Range, SearchOutcome, Spectrum,
    SpectrumKind,
};
use desk_core::problem_of::{LONG_RANGE_REACH, Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use ts_rs::TS;

/// So far a shift may lie from the signal it belongs to, in ppm: one digit less than the lists show is no other value.
const SAME_SHIFT: f64 = 0.1;

/// Cross-peaks this many times above the noise are strong enough to need an explanation.
const STRONG: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    /// Speaks against the result or against its completeness.
    Objection,
    /// Should be known before anybody relies on it.
    Caution,
    /// Holds in general.
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Incomplete,
    /// The structures come from an input written by hand and not from the entries.
    WrittenByHand,
    /// The engine left entries aside.
    EntriesNotUsed,
    NothingFits,
    PoorFit,
    /// The structure concluded on is not the first in the order.
    NotFirst,
    /// An atom has another shift than the signal it was taken from.
    ShiftOffSignal,
    /// A shift at which the 13C spectrum has no signal.
    ShiftUnmeasured,
    /// Carbons without a shift; the deviation says nothing about them.
    ShiftsMissing,
    NotSeparated,
    LongRangeChanges,
    LongRangeNotTried,
    /// The structure needs correlations longer than usual that were allowed to be so.
    ReachExtended,
    /// Correlations fixed to fewer bonds than usual.
    ReachNarrowed,
    OneAtomOff,
    UnknownSurroundings,
    /// Held back and longer than four bonds in the first candidate.
    HeldBackViolated,
    /// Held back and four bonds long there.
    HeldBackLong,
    CrossPeaksUnexplained,
    Ambiguous,
    Unsupported,
    Assumed,
    NotSeen,
    FormulaUnsupported,
    SingleIsNoProof,
    Tried,
    ConstitutionOnly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Check {
    pub kind: CheckKind,
    pub weight: Weight,
    pub text: Text,
    /// What would help.
    pub next: Option<Text>,
    /// Atoms, correlations, peaks and runs this is about.
    pub refs: Vec<Id>,
}

/// A result and what it was made from.
pub struct Result<'a> {
    pub outcome: SearchOutcome,
    pub stored: &'a StoredCandidates,
    pub ranked: &'a CandidateList,
}

fn check(kind: CheckKind, weight: Weight, text: Text, next: Option<Text>, refs: Vec<Id>) -> Check {
    Check { kind, weight, text, next, refs }
}

/// `C3, C7 and C9`, or the first few of a long list.
fn listed(names: &[String], and: &str, more: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] if names.len() <= 5 => format!("{} {and} {last}", first.join(", ")),
        _ => format!("{} {and} {} {more}", names[..4].join(", "), names.len() - 4),
    }
}

fn both(names: &[String]) -> (String, String) {
    (listed(names, "and", "more"), listed(names, "und", "weitere"))
}

/// The structure the list is about, as a subject and after "bei".
struct Who {
    en: String,
    de: String,
    bei: String,
}

struct View<'a> {
    state: &'a State,
    posed: Posed,
    result: &'a Result<'a>,
    /// The candidate the list is about: the one concluded on, or else the first.
    about: Option<&'a Candidate>,
}

impl View<'_> {
    fn label(&self, id: &Id) -> String {
        self.state.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone())
    }

    fn atom(&self, index: usize) -> Option<&Id> {
        self.result.stored.atoms.get(index)
    }

    fn name(&self, index: usize) -> String {
        self.atom(index).map_or_else(|| format!("#{}", index + 1), |id| self.label(id))
    }

    fn link(&self, link: &Link) -> String {
        crate::insight::name_of_link(self.state, link)
    }

    fn first(&self) -> Option<&Candidate> {
        self.result.ranked.items.first()
    }

    fn is_first(&self) -> bool {
        self.about.zip(self.first()).is_none_or(|(a, b)| std::ptr::eq(a, b))
    }

    fn who(&self) -> Who {
        match self.about {
            Some(c) if !self.is_first() => {
                let name = format!("andidate {}", c.rank);
                let de = format!("Kandidat {}", c.rank);
                Who { en: format!("c{name}"), bei: format!("bei {de}"), de }
            }
            _ => Who {
                en: "the first candidate".into(),
                de: "der erste Kandidat".into(),
                bei: "beim ersten Kandidaten".into(),
            },
        }
    }

    /// The engine's record of a candidate of the list and the assignment that fits all entries best.
    fn found(&self, candidate: &Candidate) -> Option<(&case_engine::search::Candidate, &Structure)> {
        crate::candidates::found(self.result.stored, candidate)
    }
}

/// Everything that can be said about a result without searching again. `key` names the candidate it is about; the first one
/// without it.
pub fn of(state: &State, result: &Result<'_>, key: Option<&str>) -> Vec<Check> {
    let named = key.and_then(|k| result.ranked.items.iter().find(|c| c.key == k));
    let view = View { state, posed: pose(state), result, about: named.or(result.ranked.items.first()) };
    let mut list = Vec::new();
    basis(&view, &mut list);
    completeness(&view, &mut list);
    // A wrong shift may be why the fit is bad, or why it is good.
    shifts(&view, &mut list);
    fit(&view, &mut list);
    separation(&view, &mut list);
    // What follows compares the entries with the structures, atom by atom.
    if result.stored.follows_entries() {
        reach(&view, &mut list);
        long_range(&view, &mut list);
        evidence(&view, &mut list);
    }
    data(&view, &mut list);
    general(&view, &mut list);
    list.sort_by_key(|c| c.weight);
    list
}

/// Whether the structures satisfy what is entered at all.
fn basis(view: &View<'_>, list: &mut Vec<Check>) {
    let stored = view.result.stored;
    if stored.by_hand {
        list.push(check(
            CheckKind::WrittenByHand,
            Weight::Objection,
            text!(
                "The LSD input was written by hand. These structures satisfy that text; whether they satisfy the entries of the project was not checked.",
                "Die LSD-Eingabe wurde von Hand geschrieben. Diese Strukturen erfüllen den Text; ob sie die Einträge des Projekts erfüllen, wurde nicht geprüft."
            ),
            Some(text!(
                "Return to the generated input before you conclude anything.",
                "Kehre zur erzeugten Eingabe zurück, bevor Du etwas daraus schließt."
            )),
            vec![],
        ));
        return;
    }
    let unchecked: Vec<_> = stored.unused.iter().filter(|u| !u.checked).collect();
    let entries = |part: &str| unchecked.iter().filter(|u| u.part == part).map(|u| u.entries).sum::<u32>();
    let (links, others) = (entries("links"), entries("bonds") + entries("rules"));
    let mut names = Vec::new();
    if links > 0 {
        let s = if links == 1 { ("", "") } else { ("s", "en") };
        names.push((format!("{links} correlation{}", s.0), format!("{links} Korrelation{}", s.1)));
    }
    if others > 0 {
        names.push(if others == 1 {
            ("1 bond or rule".to_owned(), "1 Bindung oder Regel".to_owned())
        } else {
            (format!("{others} bonds and rules"), format!("{others} Bindungen und Regeln"))
        });
    }
    if names.is_empty() {
        return;
    }
    let join =
        |side: fn(&(String, String)) -> &String| names.iter().map(|n| side(n).as_str()).collect::<Vec<_>>().join(", ");
    let (en, de) = (join(|n| &n.0), join(|n| &n.1));
    list.push(check(
        CheckKind::EntriesNotUsed,
        Weight::Objection,
        text!(
            "The engine knows only the formula and small rings. Left aside: {en}. The app cannot check that afterwards either, because these structures do not say which carbon is which.",
            "Die Engine kennt nur Summenformel und kleine Ringe. Unbenutzt blieb: {de}. Auch die App kann das hinterher nicht prüfen, weil diese Strukturen nicht sagen, welcher Kohlenstoff welcher ist."
        ),
        Some(text!("Search with LSD.", "Suche mit LSD.")),
        vec![],
    ));
}

/// Names and ids of the entries that exclude each other by themselves; `None` if none are known or one is gone by now.
fn clash(view: &View<'_>) -> Option<(Vec<Text>, Vec<Id>)> {
    let known = view.posed.problem.statements();
    let named = view.result.stored.clash.iter().map(|name| {
        let statement = known.iter().find(|s| s.to_string() == *name)?;
        Some(crate::insight::culprit(view.state, &view.posed, statement))
    });
    let named = named.collect::<Option<Vec<_>>>().filter(|list| !list.is_empty())?;
    let refs = named.iter().filter_map(|c| c.id.clone()).collect();
    Some((named.into_iter().map(|c| c.text).collect(), refs))
}

fn completeness(view: &View<'_>, list: &mut Vec<Check>) {
    let n = view.result.stored.candidates.len();
    if view.result.outcome == SearchOutcome::Refused {
        list.push(check(
            CheckKind::NothingFits,
            Weight::Objection,
            text!(
                "The entries contradict each other before anything is searched: hydrogens, valences and fixed bonds cannot be brought together with the formula.",
                "Die Einträge widersprechen sich schon vor der Suche: Wasserstoffe, Valenzen und feste Bindungen lassen sich nicht mit der Summenformel vereinen."
            ),
            Some(text!(
                "The balance below the list of atoms says what is missing or too much.",
                "Die Bilanz unter der Atomliste sagt, was fehlt oder zu viel ist."
            )),
            vec![],
        ));
    } else if !view.result.outcome.is_complete() {
        let (en, de) = match view.result.outcome {
            SearchOutcome::TimeLimit => ("the time was up", "die Zeit war um"),
            SearchOutcome::SolutionLimit => {
                ("the largest number of solutions was reached", "die größte Lösungszahl war erreicht")
            }
            SearchOutcome::CombinationLimit => {
                ("not every open alternative was searched", "nicht jede offene Alternative wurde durchsucht")
            }
            SearchOutcome::Cancelled => ("it was stopped", "sie wurde angehalten"),
            _ => ("it did not run properly", "sie lief nicht richtig"),
        };
        // It may have found them all without knowing. Said is what is known.
        let found = match n {
            0 => text!(
                "It found nothing until then, which says nothing.",
                "Bis dahin fand sie nichts, und das besagt nichts."
            ),
            1 => text!(
                "There may be more than the 1 structure found.",
                "Vielleicht passt mehr als die 1 gefundene Struktur."
            ),
            n => text!(
                "There may be more than the {n} structures found.",
                "Vielleicht passen mehr als die {n} gefundenen Strukturen."
            ),
        };
        list.push(check(
            CheckKind::Incomplete,
            Weight::Objection,
            Text::new(
                format!("The search is incomplete: {en}. {}", found.en),
                format!("Die Suche ist unvollständig: {de}. {}", found.de),
            ),
            Some(text!(
                "Add what the spectra still offer, or raise the limit.",
                "Ergänze, was die Spektren noch hergeben, oder erhöhe die Grenze."
            )),
            vec![],
        ));
    } else if n == 0 && view.result.stored.by_hand {
        list.push(check(
            CheckKind::NothingFits,
            Weight::Objection,
            text!(
                "No structure satisfies the LSD input written by hand.",
                "Keine Struktur erfüllt die von Hand geschriebene LSD-Eingabe."
            ),
            None,
            vec![],
        ));
    } else if let Some((names, refs)) = clash(view).filter(|_| n == 0) {
        let side = |of: fn(&Text) -> &String| names.iter().map(|n| of(n).clone()).collect::<Vec<_>>();
        let (en, de) = (listed(&side(|t| &t.en), "and", "more"), listed(&side(|t| &t.de), "und", "weitere"));
        list.push(check(
            CheckKind::NothingFits,
            Weight::Objection,
            if names.len() == 1 {
                text!(
                    "No structure satisfies all entries. {en} is impossible with these atoms, whatever the other entries say.",
                    "Keine Struktur erfüllt alle Einträge. {de} ist mit diesen Atomen unmöglich, was immer die anderen Einträge sagen."
                )
            } else {
                text!(
                    "No structure satisfies all entries. These exclude each other, whatever the others say: {en}.",
                    "Keine Struktur erfüllt alle Einträge. Diese schließen einander aus, was immer die anderen sagen: {de}."
                )
            },
            Some(text!(
                "One of them is wrong or too strict. Change it or take it back.",
                "Einer davon ist falsch oder zu streng. Ändere ihn, oder nimm ihn zurück."
            )),
            refs,
        ));
    } else if n == 0 {
        list.push(check(
            CheckKind::NothingFits,
            Weight::Objection,
            text!(
                "No structure satisfies all entries. At least one of them is wrong or too strict.",
                "Keine Struktur erfüllt alle Einträge. Mindestens einer davon ist falsch oder zu streng."
            ),
            Some(text!(
                "Hold back weak correlations first; they are often couplings over four bonds.",
                "Halte zuerst schwache Korrelationen zurück; oft sind es Kopplungen über vier Bindungen."
            )),
            vec![],
        ));
    }
}

fn fit(view: &View<'_>, list: &mut Vec<Check>) {
    let Some(first) = view.about else { return };
    let ranked = view.result.ranked;
    let Who { en, de, bei } = view.who();
    if !view.is_first()
        && !first.tied
        && let (Some(best), Some(mean)) = (view.first().and_then(|c| c.mean), first.mean)
    {
        list.push(check(
            CheckKind::NotFirst,
            Weight::Objection,
            text!(
                "By all 13C shifts together another candidate comes first, with {best:.1} ppm on average. For {en} it is {mean:.1} ppm.",
                "Nach allen 13C-Verschiebungen zusammen steht ein anderer Kandidat vorn, mit {best:.1} ppm im Mittel. {de} hat {mean:.1} ppm."
            ),
            Some(text!(
                "Say what speaks for this one all the same.",
                "Sag, was trotzdem für diesen spricht."
            )),
            vec![],
        ));
    }
    let (Some(mean), Some(usual)) = (first.mean, ranked.usual_mean) else { return };
    let outside: Vec<&crate::candidates::CandidateAtom> = first.atoms.iter().filter(|a| a.outside).collect();
    let ids: Vec<Id> = outside.iter().filter_map(|a| a.id.clone()).collect();
    let too_many = ranked.usual_outside.is_some_and(|most| first.outside > most);
    if mean > usual || too_many {
        list.push(check(
            CheckKind::PoorFit,
            Weight::Objection,
            if view.is_first() {
                text!(
                    "Even the first candidate fits the 13C shifts badly: {mean:.1} ppm on average, {} of {} carbons far off. Right structures of this size usually stay below {usual:.1} ppm. The right structure may not be in the list.",
                    "Selbst der erste Kandidat passt schlecht zu den 13C-Verschiebungen: im Mittel {mean:.1} ppm, {} von {} Kohlenstoffen weit daneben. Richtige Strukturen dieser Größe bleiben meist unter {usual:.1} ppm. Die richtige Struktur fehlt womöglich in der Liste.";
                    first.outside, first.compared
                )
            } else {
                text!(
                    "Candidate {} fits the 13C shifts badly: {mean:.1} ppm on average, {} of {} carbons far off. Right structures of this size usually stay below {usual:.1} ppm.",
                    "Kandidat {} passt schlecht zu den 13C-Verschiebungen: im Mittel {mean:.1} ppm, {} von {} Kohlenstoffen weit daneben. Richtige Strukturen dieser Größe bleiben meist unter {usual:.1} ppm.";
                    first.rank, first.outside, first.compared
                )
            },
            Some(text!(
                "Question the entries that exclude other structures, above all weak correlations and decided hydrogen counts.",
                "Stelle die Einträge infrage, die andere Strukturen ausschließen, vor allem schwache Korrelationen und festgelegte Wasserstoffzahlen."
            )),
            ids,
        ));
    } else {
        for atom in outside {
            let (Some(id), Some(seen), Some(expected)) = (&atom.id, atom.observed, atom.predicted) else { continue };
            let name = view.label(id);
            list.push(check(
                CheckKind::OneAtomOff,
                Weight::Note,
                text!(
                    "{name} is off in {en}: measured {seen:.1}, predicted {expected:.1} ppm. The mean is good, and one or two such carbons occur in right structures as well.",
                    "{name} liegt {bei} daneben: gemessen {seen:.1}, vorhergesagt {expected:.1} ppm. Das Mittel ist gut, und ein oder zwei solche Kohlenstoffe kommen auch bei richtigen Strukturen vor."
                ),
                Some(text!("Look at what {name} is bonded to.", "Sieh Dir an, woran {name} gebunden ist.")),
                vec![id.clone()],
            ));
        }
    }
    let unknown: Vec<&Id> = first.atoms.iter().filter(|a| a.uncertain).filter_map(|a| a.id.as_ref()).collect();
    if !unknown.is_empty() {
        let (en, de) = both(&unknown.iter().map(|id| view.label(id)).collect::<Vec<_>>());
        list.push(check(
            CheckKind::UnknownSurroundings,
            Weight::Caution,
            text!(
                "The shift prediction has never seen surroundings like those of {en}. Its values there count for nothing.",
                "Die Verschiebungsvorhersage kennt keine Umgebung wie die von {de}. Ihre Werte zählen dort nicht."
            ),
            None,
            unknown.into_iter().cloned().collect(),
        ));
    }
}

/// Whether the shifts compared with the prediction are those that were measured, and whether every carbon has one.
fn shifts(view: &View<'_>, list: &mut Vec<Check>) {
    let atoms: Vec<&Atom> = desk_core::exec::in_order(view.state.all::<Atom>().collect());
    let mut off = Vec::new();
    for atom in &atoms {
        let Some((shift, signal)) = atom.shift.zip(atom.peak.as_ref()) else { continue };
        let (from, to) = match (view.state.get::<Peak>(signal), view.state.get::<Range>(signal)) {
            // Along the indirect axis of a 2D spectrum a carbon is not known so well.
            (Some(p), _) if p.at.len() > 1 => (p.at[0] - 1.0, p.at[0] + 1.0),
            (Some(p), _) if !p.at.is_empty() => (p.at[0] - SAME_SHIFT, p.at[0] + SAME_SHIFT),
            (_, Some(r)) => (r.from.min(r.to) - SAME_SHIFT, r.from.max(r.to) + SAME_SHIFT),
            _ => continue,
        };
        if shift < from || shift > to {
            let middle = f64::midpoint(from, to);
            let name = &atom.label;
            off.push((
                text!("{name} {shift:.2} (signal {middle:.2})", "{name} {shift:.2} (Signal {middle:.2})"),
                atom.id.clone(),
            ));
        }
    }
    if !off.is_empty() {
        let (names, refs): (Vec<Text>, Vec<Id>) = off.into_iter().unzip();
        // Each of them may be the slip of the pen, so none is left out.
        let join = |side: fn(&Text) -> &String| names.iter().map(|n| side(n).as_str()).collect::<Vec<_>>().join(", ");
        let (en, de) = (join(|n| &n.en), join(|n| &n.de));
        list.push(check(
            CheckKind::ShiftOffSignal,
            Weight::Objection,
            text!(
                "Shifts were entered that are not those of the signals they belong to, in ppm: {en}. The comparison with the prediction uses the values entered, not the measured ones.",
                "Eingetragen sind Verschiebungen, die nicht die ihrer Signale sind, in ppm: {de}. Der Vergleich mit der Vorhersage benutzt die eingetragenen Werte, nicht die gemessenen."
            ),
            Some(text!(
                "Enter the value of the signal, or assign the signal that belongs to the atom.",
                "Trag den Wert des Signals ein, oder ordne dem Atom das Signal zu, das zu ihm gehört."
            )),
            refs,
        ));
    }
    // Only where a 13C spectrum with picked peaks could have shown it.
    let is_carbon = |id: &Id| {
        let kind = view.state.get::<Spectrum>(id).map(|s| s.kind);
        matches!(kind, Some(SpectrumKind::Carbon | SpectrumKind::Apt))
    };
    let lines: Vec<f64> = view
        .state
        .all::<Peak>()
        .filter(|p| p.role == PeakRole::Signal && is_carbon(&p.spectrum))
        .filter_map(|p| p.at.first().copied())
        .collect();
    let alone: Vec<&&Atom> = atoms
        .iter()
        .filter(|a| a.element == "C" && a.peak.is_none() && !lines.is_empty())
        .filter(|a| a.shift.is_some_and(|s| lines.iter().all(|l| (l - s).abs() > SAME_SHIFT)))
        .collect();
    if !alone.is_empty() {
        let names: Vec<String> =
            alone.iter().map(|a| format!("{} {:.2}", a.label, a.shift.unwrap_or_default())).collect();
        let (en, de) = both(&names);
        list.push(check(
            CheckKind::ShiftUnmeasured,
            Weight::Caution,
            text!(
                "The 13C spectrum has no signal at the shift entered, in ppm: {en}.",
                "Das 13C-Spektrum hat bei der eingetragenen Verschiebung kein Signal, in ppm: {de}."
            ),
            Some(text!("Say where the value comes from.", "Halte fest, woher der Wert stammt.")),
            alone.iter().map(|a| a.id.clone()).collect(),
        ));
    }
    let carbons = atoms.iter().filter(|a| a.element == "C").count();
    let bare: Vec<&&Atom> = atoms.iter().filter(|a| a.element == "C" && a.shift.is_none()).collect();
    if !bare.is_empty() && bare.len() < carbons && !view.result.stored.candidates.is_empty() {
        let (en, de) = both(&bare.iter().map(|a| a.label.clone()).collect::<Vec<_>>());
        let (n, rest) = (bare.len(), carbons - bare.len());
        list.push(check(
            CheckKind::ShiftsMissing,
            Weight::Caution,
            if n == 1 {
                text!(
                    "1 of {carbons} carbons has no shift: {en}. The mean deviation covers only the other {rest} and says nothing about it.",
                    "1 von {carbons} Kohlenstoffen hat keine Verschiebung: {de}. Die mittlere Abweichung gilt nur für die übrigen {rest} und sagt über ihn nichts."
                )
            } else {
                text!(
                    "{n} of {carbons} carbons have no shift: {en}. The mean deviation covers only the other {rest} and says nothing about these.",
                    "{n} von {carbons} Kohlenstoffen haben keine Verschiebung: {de}. Die mittlere Abweichung gilt nur für die übrigen {rest} und sagt über diese nichts."
                )
            },
            Some(text!(
                "Look for the missing signal among the weak lines of the 13C spectrum and in the HMBC.",
                "Such das fehlende Signal unter den schwachen Linien des 13C-Spektrums und im HMBC."
            )),
            bare.iter().map(|a| a.id.clone()).collect(),
        ));
    }
}

fn separation(view: &View<'_>, list: &mut Vec<Check>) {
    let tied: Vec<&Candidate> = view.result.ranked.items.iter().filter(|c| c.rank == 1 || c.tied).collect();
    if tied.len() < 2 {
        return;
    }
    let atomwise = view.result.stored.follows_entries();
    let engine: Vec<case_engine::search::Candidate> =
        tied.iter().filter(|_| atomwise).filter_map(|c| view.found(c).map(|(found, _)| found.clone())).collect();
    let evidence = if atomwise { next_evidence(&view.posed.problem, &engine, 1) } else { Vec::new() };
    let next = evidence.first().map(|e| {
        let (a, b, k) = (view.name(e.a), view.name(e.b), e.never);
        let kind = if e.kind == Kind::Cosy { "COSY" } else { "HMBC" };
        let (drop, fall) = if k == 1 { ("drops", "fällt") } else { ("drop", "fallen") };
        text!(
            "Look for a {kind} correlation between H-{b} and {a}: if it is there, {k} of them {drop} out.",
            "Suche nach einer {kind}-Korrelation zwischen H-{b} und {a}: Gibt es sie, {fall} {k} davon weg."
        )
    });
    let refs = evidence.first().map(|e| [e.a, e.b].iter().filter_map(|i| view.atom(*i).cloned()).collect());
    list.push(check(
        CheckKind::NotSeparated,
        Weight::Objection,
        text!(
            "The 13C shifts do not separate the first {} candidates.",
            "Die 13C-Verschiebungen trennen die ersten {} Kandidaten nicht.";
            tied.len()
        ),
        next.or_else(|| {
            atomwise.then(|| text!(
                "No further HMBC or COSY correlation would separate them. Another experiment is needed, such as NOESY or a 1,1-ADEQUATE.",
                "Keine weitere HMBC- oder COSY-Korrelation würde sie trennen. Nötig ist ein anderes Experiment, etwa NOESY oder 1,1-ADEQUATE."
            ))
        }),
        refs.unwrap_or_default(),
    ));
}

/// Correlations in use that are longer than usual in a structure, with the bonds they span there.
pub(crate) fn stretched(state: &State, posed: &Posed, structure: &Structure) -> Vec<(Id, String, u8)> {
    let distances = structure.distances();
    let used = posed.problem.links.iter().filter(|l| l.used && l.kind != Kind::OneBond);
    used.filter_map(|l| {
        let bonds = span(l, structure, &distances).filter(|b| *b > l.kind.usual_reach().1)?;
        let link = state.get::<Link>(&Id::from(l.id.as_str()))?;
        Some((link.id.clone(), crate::insight::name_of_link(state, link), bonds))
    })
    .collect()
}

/// Correlations that were allowed or held to other numbers of bonds than usual: the result rests on that.
fn reach(view: &View<'_>, list: &mut Vec<Check>) {
    let own = crate::stability::own_reach(view.state, &view.posed);
    let usual = |id: &Id| view.state.get::<Link>(id).map_or([2, 3], |l| l.kind.usual_reach());
    let Who { en: who, bei, .. } = view.who();
    let needed = view.about.and_then(|c| view.found(c)).map(|(_, s)| stretched(view.state, &view.posed, s));
    let needed = needed.unwrap_or_default();
    if !needed.is_empty() {
        let names: Vec<String> = needed.iter().map(|(_, name, bonds)| format!("{name}: {bonds}")).collect();
        let (en, de) = both(&names);
        list.push(check(
            CheckKind::ReachExtended,
            Weight::Caution,
            if needed.len() == 1 {
                text!(
                    "One correlation in use is no ordinary one in {who}. It spans more bonds than usual, as was allowed: {en}. Read as an ordinary one, it would exclude this structure.",
                    "Eine benutzte Korrelation ist {bei} keine gewöhnliche. Sie geht über mehr Bindungen als üblich, wie es erlaubt wurde: {de}. Als gewöhnliche gelesen, schlösse sie diese Struktur aus."
                )
            } else {
                text!(
                    "{} correlations in use are no ordinary ones in {who}. They span more bonds than usual, as was allowed: {en}. Read as ordinary ones, they would exclude this structure.",
                    "{} benutzte Korrelationen sind {bei} keine gewöhnlichen. Sie gehen über mehr Bindungen als üblich, wie es erlaubt wurde: {de}. Als gewöhnliche gelesen, schlössen sie diese Struktur aus.";
                    needed.len()
                )
            },
            Some(text!(
                "That needs a reason, such as a double bond or a W-shaped chain on the way.",
                "Das braucht einen Grund, etwa eine Doppelbindung oder eine W-Anordnung auf dem Weg."
            )),
            needed.iter().map(|n| n.0.clone()).collect(),
        ));
    }
    let idle: Vec<_> =
        own.iter().filter(|o| o.reach[1] > usual(&o.id)[1] && needed.iter().all(|n| n.0 != o.id)).collect();
    if !idle.is_empty() {
        let (en, de) = both(&idle.iter().map(|o| format!("{}: {}", o.text.en, o.reach[1])).collect::<Vec<_>>());
        list.push(check(
            CheckKind::ReachExtended,
            Weight::Note,
            text!(
                "Correlations that may span more bonds than usual, though {who} does not need it: {en}.",
                "Korrelationen, die über mehr Bindungen gehen dürfen als üblich, obwohl es {bei} nicht nötig ist: {de}."
            ),
            None,
            idle.iter().map(|o| o.id.clone()).collect(),
        ));
    }
    let narrow: Vec<_> = own.iter().filter(|o| o.reach[1] <= usual(&o.id)[1]).collect();
    if !narrow.is_empty() {
        let bonds = |o: &crate::stability::OwnReach| match o.reach {
            [from, to] if from == to => format!("{}: {from}", o.text.en),
            [from, to] => format!("{}: {from}–{to}", o.text.en),
        };
        let (en, de) = both(&narrow.iter().map(|o| bonds(o)).collect::<Vec<_>>());
        list.push(check(
            CheckKind::ReachNarrowed,
            Weight::Caution,
            text!(
                "Correlations held to fewer bonds than usual: {en}. No search with long-range couplings loosens them.",
                "Korrelationen, die auf weniger Bindungen festgelegt sind als üblich: {de}. Keine Suche mit Fernkopplungen lockert sie."
            ),
            None,
            narrow.iter().map(|o| o.id.clone()).collect(),
        ));
    }
}

fn long_range(view: &View<'_>, list: &mut Vec<Check>) {
    let hmbc = view.posed.problem.links.iter().any(|l| l.used && l.kind == Kind::Hmbc && l.reach.is_none());
    if view.posed.problem.long_range > 0 || !hmbc || view.result.stored.candidates.is_empty() {
        return;
    }
    let n = view.result.stored.candidates.len();
    let tried: Vec<(u8, &EngineRun)> =
        (1..=3u8).filter_map(|n| Some((n, crate::stability::finished(view.state, &view.posed, n)?))).collect();
    let best = |of: &Id| {
        let of_run = |r: &&desk_core::model::Ranking| r.run == *of;
        view.state.all::<desk_core::model::Ranking>().filter(of_run).last()?.best.first().cloned()
    };
    // The search with the fewest long correlations that has another first candidate, or else the one with the most.
    let another = |r: &EngineRun| best(&r.id).zip(view.first()).is_some_and(|(there, here)| there.key != here.key);
    let Some((allowed, run)) = tried.iter().find(|(_, r)| another(r)).or(tried.last()).copied() else {
        // Those with a reach of their own are named by a check of their own.
        let (en, de) = if crate::stability::own_reach(view.state, &view.posed).is_empty() {
            ("All correlations count as couplings", "Alle Korrelationen zählen als Kopplungen")
        } else {
            ("Every other correlation counts as a coupling", "Jede andere Korrelation zählt als Kopplung")
        };
        list.push(check(
            CheckKind::LongRangeNotTried,
            Weight::Caution,
            text!(
                "{en} over two or three bonds. Not yet searched is what else fits if one of them spans {LONG_RANGE_REACH} bonds.",
                "{de} über zwei oder drei Bindungen. Noch nicht gesucht ist, was sonst passt, wenn eine davon über {LONG_RANGE_REACH} Bindungen geht."
            ),
            Some(text!(
                "Search once with one long-range coupling allowed.",
                "Suche einmal mit einer erlaubten Fernkopplung."
            )),
            vec![],
        ));
        return;
    };
    let more = (run.structures as usize).saturating_sub(n);
    if more == 0 {
        return;
    }
    // One stopped by a limit found at least so many.
    let least = if run.outcome.is_complete() { ("", "") } else { ("at least ", "mindestens ") };
    let (en, de) = if allowed == 1 {
        ("one correlation may span".to_owned(), "Darf eine Korrelation".to_owned())
    } else {
        (format!("{allowed} correlations may span"), format!("Dürfen {allowed} Korrelationen"))
    };
    let (more_en, more_de) = (format!("{}{more}", least.0), format!("{}{more}", least.1));
    let there = best(&run.id).zip(view.first());
    let (weight, words) = match there {
        Some((there, here)) if there.key != here.key => (
            Weight::Objection,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} more structures fit, and another one takes the first place.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, passen {more_de} weitere Strukturen, und eine andere steht an erster Stelle."
            ),
        ),
        // Among those found; others may come before it.
        Some(_) if !run.outcome.is_complete() => (
            Weight::Caution,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} more structures fit. The first place stays the same as far as was searched.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, passen {more_de} weitere Strukturen. Der erste Platz bleibt derselbe, soweit gesucht wurde."
            ),
        ),
        Some(_) => (
            Weight::Note,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} more structures fit. The first place stays the same.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, passen {more_de} weitere Strukturen. Der erste Platz bleibt derselbe."
            ),
        ),
        None => (
            Weight::Caution,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} more structures fit.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, passen {more_de} weitere Strukturen."
            ),
        ),
    };
    let next = (allowed < crate::stability::MOST && run.outcome.is_complete()).then(|| {
        text!("Two long-range couplings have not been tried yet.", "Zwei Fernkopplungen sind noch nicht probiert.")
    });
    list.push(check(CheckKind::LongRangeChanges, weight, words, next, vec![run.id.clone()]));
}

fn evidence(view: &View<'_>, list: &mut Vec<Check>) {
    let Some((candidate, structure)) = view.about.and_then(|c| view.found(c)) else { return };
    // The assignment that is drawn, not another one of the same structure.
    let candidate =
        &case_engine::search::Candidate { identity: candidate.identity.clone(), assignments: vec![structure.clone()] };
    let Who { en: who, de: wer, bei } = view.who();
    let problem = &view.posed.problem;
    let held: Vec<case_engine::problem::LinkSpec> =
        problem.links.iter().filter(|l| !l.used && l.kind != Kind::OneBond).cloned().collect();
    let rows = compare(problem, &held, &[candidate]).links;
    // Four bonds and more than four mean different things; each group is one entry, or the list would drown the rest.
    let mut four = Vec::new();
    let mut further = Vec::new();
    for row in rows {
        let (Some(false), Some(Some(bonds))) = (row.within.first(), row.bonds.first()) else { continue };
        let id = Id::from(row.id.as_str());
        let Some(link) = view.state.get::<Link>(&id) else { continue };
        if *bonds > LONG_RANGE_REACH {
            further.push((format!("{}: {bonds}", view.link(link)), id));
        } else {
            four.push((view.link(link), id));
        }
    }
    if !further.is_empty() {
        let (names, refs): (Vec<String>, Vec<Id>) = further.into_iter().unzip();
        let (en, de) = both(&names);
        list.push(check(
            CheckKind::HeldBackViolated,
            Weight::Caution,
            text!(
                "Correlations held back that span more than four bonds in {who}: {en}. They speak against it unless they are something else, such as an impurity or noise along a strong signal.",
                "Zurückgehaltene Korrelationen, die {bei} über mehr als vier Bindungen gehen: {de}. Sie sprechen gegen ihn, sofern sie nichts anderes sind, etwa eine Verunreinigung oder Rauschen entlang eines starken Signals."
            ),
            Some(text!("Look at these cross-peaks in the spectrum.", "Sieh Dir diese Kreuzsignale im Spektrum an.")),
            refs,
        ));
    }
    if !four.is_empty() {
        let (names, refs): (Vec<String>, Vec<Id>) = four.into_iter().unzip();
        let (en, de) = both(&names);
        let n = names.len();
        list.push(check(
            CheckKind::HeldBackLong,
            Weight::Caution,
            text!(
                "{n} correlations held back span four bonds in {who}: {en}. That is possible, above all along double bonds or a W-shaped chain, but each of them needs such a reason.",
                "{n} zurückgehaltene Korrelationen gehen {bei} über vier Bindungen: {de}. Das kommt vor, vor allem entlang von Doppelbindungen oder in W-Anordnung, aber jede davon braucht so einen Grund."
            ),
            None,
            refs,
        ));
    }
    let traced = support(problem, structure);
    // Nothing can be seen beyond an atom at the end of a chain that carries no proton, such as the oxygen of C=O.
    let near = structure.neighbours();
    let silent =
        |i: usize| near[i].len() == 1 && structure.nodes[i].hydrogens == 0 && structure.nodes[i].element != "C";
    let (assumed, bare): (Vec<_>, Vec<_>) =
        traced.unsupported_bonds().filter(|b| !silent(b.a) && !silent(b.b)).partition(|b| !b.assumed.is_empty());
    for (bonds, kind) in [(bare, CheckKind::Unsupported), (assumed, CheckKind::Assumed)] {
        if bonds.is_empty() {
            continue;
        }
        let names: Vec<String> = bonds.iter().map(|b| format!("{}–{}", view.name(b.a), view.name(b.b))).collect();
        let (en, de) = both(&names);
        let refs: BTreeSet<Id> = bonds.iter().flat_map(|b| [b.a, b.b]).filter_map(|i| view.atom(i).cloned()).collect();
        let words = if kind == CheckKind::Assumed {
            text!(
                "No correlation supports {en}; you entered it as given.",
                "Keine Korrelation stützt {de}; Du hast das als gegeben eingetragen."
            )
        } else {
            text!(
                "No correlation leads over {en}. These bonds follow only from what is left over.",
                "Über {de} führt keine Korrelation. Diese Bindungen ergeben sich nur aus dem, was übrig bleibt."
            )
        };
        list.push(check(kind, Weight::Caution, words, None, refs.into_iter().collect()));
    }
    let missing: Vec<_> = traced.not_seen.iter().filter(|e| e.held.is_empty()).collect();
    if !missing.is_empty() {
        let kind = |e: &case_engine::insight::Expected| if e.kind == Kind::Cosy { "COSY" } else { "HMBC" };
        let name =
            |e: &&case_engine::insight::Expected| format!("{} H-{} – {}", kind(e), view.name(e.b), view.name(e.a));
        let names: Vec<String> = missing.iter().map(name).collect();
        let (en, de) = both(&names);
        let n = missing.len();
        list.push(check(
            CheckKind::NotSeen,
            Weight::Note,
            text!(
                "{n} couplings over two or three bonds that {who} should have were not noted: {en}. This is a hint only; small couplings give no signal.",
                "{n} Kopplungen über zwei oder drei Bindungen, die {wer} haben müsste, sind nicht verzeichnet: {de}. Das ist nur ein Hinweis; kleine Kopplungen geben kein Signal."
            ),
            None,
            missing.iter().take(4).flat_map(|e| [e.a, e.b]).filter_map(|i| view.atom(i).cloned()).collect::<BTreeSet<_>>().into_iter().collect(),
        ));
    }
}

fn data(view: &View<'_>, list: &mut Vec<Check>) {
    let links: Vec<&Link> = view.state.all::<Link>().collect();
    let explained: HashSet<&Id> = links.iter().filter_map(|l| l.peak.as_ref()).collect();
    let started: HashSet<&Id> =
        links.iter().filter_map(|l| view.state.get::<Peak>(l.peak.as_ref()?)).map(|p| &p.spectrum).collect();
    let lost: Vec<&Peak> = view
        .state
        .all::<Peak>()
        .filter(|p| p.role == PeakRole::Signal && p.snr.is_some_and(|s| s >= STRONG) && p.hint.is_none())
        .filter(|p| !explained.contains(&p.id) && started.contains(&p.spectrum))
        .filter(|p| {
            view.state
                .get::<Spectrum>(&p.spectrum)
                .is_some_and(|s| matches!(s.kind, SpectrumKind::Hmbc | SpectrumKind::Hsqc | SpectrumKind::Hmqc))
        })
        .collect();
    if !lost.is_empty() {
        let names: Vec<String> =
            lost.iter().map(|p| p.at.iter().rev().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join("/")).collect();
        let (en, de) = both(&names);
        list.push(check(
            CheckKind::CrossPeaksUnexplained,
            Weight::Caution,
            text!(
                "Strong cross-peaks belong to no atom of the list: {en}. A carbon may be missing, often a quaternary one.",
                "Starke Kreuzsignale gehören zu keinem Atom der Liste: {de}. Womöglich fehlt ein Kohlenstoff, oft ein quartärer."
            ),
            Some(text!(
                "Compare them with the weak lines of the 13C spectrum.",
                "Vergleiche sie mit den schwachen Linien des 13C-Spektrums."
            )),
            lost.iter().map(|p| p.id.clone()).collect(),
        ));
    }
    let open: Vec<&&Link> =
        links.iter().filter(|l| l.status == LinkStatus::Used && (l.a.len() > 1 || l.b.len() > 1)).collect();
    if !open.is_empty() {
        let (en, de) = both(&open.iter().map(|l| view.link(l)).collect::<Vec<_>>());
        list.push(check(
            CheckKind::Ambiguous,
            Weight::Caution,
            text!(
                "{} correlations fit several atoms and leave that open: {en}.",
                "{} Korrelationen passen zu mehreren Atomen und lassen das offen: {de}.";
                open.len()
            ),
            None,
            open.iter().map(|l| l.id.clone()).collect(),
        ));
    }
    let sample = view.state.sample();
    if !sample.formula.is_empty() && sample.exact_mass.is_none() {
        let by = match sample.formula_origin {
            Some(Origin::Ai { .. }) => text!("The AI entered the formula", "Die Summenformel stammt von der KI"),
            Some(Origin::Imported { .. } | Origin::Measured) => {
                text!("The formula comes from the data", "Die Summenformel stammt aus den Daten")
            }
            _ => text!("The formula was entered by hand", "Die Summenformel wurde von Hand eingetragen"),
        };
        list.push(check(
            CheckKind::FormulaUnsupported,
            Weight::Note,
            Text::new(
                format!("{}; no exact mass supports it. If it is wrong, every result is wrong.", by.en),
                format!("{}; keine exakte Masse stützt sie. Ist sie falsch, sind alle Ergebnisse falsch.", by.de),
            ),
            None,
            vec!["sample".into()],
        ));
    }
}

fn general(view: &View<'_>, list: &mut Vec<Check>) {
    if view.result.stored.candidates.is_empty() {
        return;
    }
    if view.result.stored.candidates.len() == 1 && view.result.outcome.is_complete() {
        list.push(check(
            CheckKind::SingleIsNoProof,
            Weight::Caution,
            text!(
                "One structure is left. That is no proof: it only means that nothing else satisfies these entries, and one wrong entry can exclude the right structure.",
                "Eine Struktur ist übrig. Das ist kein Beweis: Es heißt nur, dass nichts anderes diese Einträge erfüllt, und ein einziger falscher Eintrag kann die richtige Struktur ausschließen."
            ),
            Some(text!(
                "Judge it by its deviation from the shifts and by what was held back.",
                "Beurteile sie nach ihrer Abweichung von den Verschiebungen und nach dem, was zurückgehalten wurde."
            )),
            vec![],
        ));
    }
    list.push(check(
        CheckKind::ConstitutionOnly,
        Weight::Note,
        text!(
            "Only the constitution was determined. Nothing is said about stereochemistry.",
            "Bestimmt wurde nur die Konstitution. Über die Stereochemie ist nichts gesagt."
        ),
        None,
        vec![],
    ));
}

/// What happened to the correlations on the way.
#[derive(Default)]
struct Tries {
    /// Correlations switched, in the order of the first time.
    links: Vec<Id>,
    /// Steps that switched some.
    steps: u32,
    /// Steps that took such a step back.
    back: u32,
    /// Steps after which the correlations searched with were others than before.
    changed: u32,
    /// Searches started on purpose.
    runs: u32,
}

/// Goes through the record. Correlations the app proposed are no tries; switching them, or changing how far they reach, is.
fn tries(app: &App) -> Option<Tries> {
    use desk_core::command::Command;
    use desk_core::journal::EntryKind;
    use desk_core::model::Entity;
    let link = |e: &Option<std::sync::Arc<Entity>>| match e.as_deref() {
        Some(Entity::Link(l)) if l.kind != desk_core::model::LinkKind::OneBond => Some(l.clone()),
        _ => None,
    };
    // What the engine gets of a correlation; nothing of one that is not in use.
    let given = |l: &Option<Link>| {
        l.as_ref()
            .filter(|l| l.status == LinkStatus::Used)
            .map(|l| (l.a.clone(), l.b.clone(), l.reach.filter(|r| *r != l.kind.usual_reach())))
    };
    app.with_desk(|desk| {
        let mut found = Tries::default();
        for entry in desk.journal().entries() {
            let command = entry.command.known();
            if entry.kind == EntryKind::Do && matches!(command, Some(Command::SearchStart { .. })) {
                found.runs += 1;
            }
            if matches!(command, Some(Command::LinksPropose { .. })) {
                continue;
            }
            let (mut switched, mut changed) = (false, false);
            for change in &entry.changes {
                let (before, after) = (link(&change.before), link(&change.after));
                changed |= given(&before) != given(&after);
                if let (Some(x), Some(y)) = (&before, &after)
                    && (x.status != y.status || given(&before) != given(&after))
                {
                    switched = true;
                    if !found.links.contains(&y.id) {
                        found.links.push(y.id.clone());
                    }
                }
            }
            found.changed += u32::from(changed);
            match entry.kind {
                EntryKind::Do | EntryKind::Redo { .. } => found.steps += u32::from(switched),
                EntryKind::Undo { .. } | EntryKind::Withdraw { .. } => found.back += u32::from(switched),
            }
        }
        Ok(found)
    })
    .ok()
}

/// How often correlations were switched on the way. Trying until one structure is left proves nothing.
fn tried(app: &App, state: &State) -> Option<Check> {
    let Tries { links, steps, back, changed, runs } = tries(app)?;
    if links.is_empty() {
        return None;
    }
    let name =
        |id: &Id| state.get::<Link>(id).map_or_else(|| id.to_string(), |l| crate::insight::name_of_link(state, l));
    let (names_en, names_de) = both(&links.iter().map(name).collect::<Vec<_>>());
    let times = |n: u32| match n {
        1 => ("once".to_owned(), "einmal".to_owned()),
        n => (format!("{n} times"), format!("{n}-mal")),
    };
    let what = match links.len() {
        1 => ("1 correlation was".to_owned(), "1 Korrelation".to_owned(), "wurde"),
        n => (format!("{n} correlations were"), format!("{n} Korrelationen"), "wurden"),
    };
    let taken = match back {
        0 => (String::new(), String::new()),
        1 => (" 1 of these steps was taken back.".to_owned(), " 1 Schritt davon wurde zurückgenommen.".to_owned()),
        n => (format!(" {n} of these steps were taken back."), format!(" {n} Schritte davon wurden zurückgenommen.")),
    };
    let started = match runs {
        0 => ("no search was".to_owned(), "wurde keine Suche".to_owned()),
        1 => ("1 search was".to_owned(), "wurde 1 Suche".to_owned()),
        n => (format!("{n} searches were"), format!("wurden {n} Suchen")),
    };
    let (steps, changed) = (times(steps), times(changed));
    let text = Text::new(
        format!(
            "{} switched on, off, held back or given another reach on the way, {} in all: {names_en}.{} The entries searched with changed {} by that, and the app searches along after each change unless that is switched off; {} started on purpose. A result found by trying needs a reason for each correlation.",
            what.0, steps.0, taken.0, changed.0, started.0
        ),
        format!(
            "Unterwegs {} {} {} ein- oder ausgeschaltet, zurückgehalten oder in der Reichweite geändert: {names_de}.{} Dadurch änderte sich {}, womit gesucht wird, und die App sucht nach jeder Änderung mit, sofern das nicht abgeschaltet ist; eigens gestartet {}. Ein Ergebnis, das durch Ausprobieren entstand, braucht für jede Korrelation einen Grund.",
            what.2, what.1, steps.1, taken.1, changed.1, started.1
        ),
    );
    Some(check(CheckKind::Tried, Weight::Note, text, None, links))
}

/// The list for the interface, the report and the AI: about the structure somebody concluded on, or else about the first.
pub fn list(app: &App, state: &State, result: &Result<'_>) -> Vec<Check> {
    let open = state.all::<Conclusion>().filter(|c| !c.withdrawn).last();
    list_about(app, state, result, open.and_then(|c| c.key.as_deref()))
}

/// The list for one of the candidates.
pub fn list_about(app: &App, state: &State, result: &Result<'_>, key: Option<&str>) -> Vec<Check> {
    let mut list = of(state, result, key);
    if !result.stored.candidates.is_empty() {
        let place = list.iter().position(|c| c.kind == CheckKind::ConstitutionOnly).unwrap_or(list.len());
        if let Some(tried) = tried(app, state) {
            list.insert(place, tried);
        }
    }
    // A conclusion that names a candidate no longer in the list hangs in the air.
    // A list cut short may just not show it.
    let whole = result.ranked.items.len() >= result.ranked.total as usize;
    if whole
        && let Some(open) = state.all::<Conclusion>().filter(|c| !c.withdrawn).last()
        && let Some(key) = &open.key
        && !result.ranked.items.is_empty()
        && result.ranked.items.iter().all(|c| c.key != *key)
    {
        list.insert(
            0,
            check(
                CheckKind::NothingFits,
                Weight::Objection,
                text!(
                    "The structure you concluded on is no longer among the candidates.",
                    "Die Struktur, auf die Du geschlossen hast, ist nicht mehr unter den Kandidaten."
                ),
                Some(text!(
                    "Withdraw the conclusion or look at what changed.",
                    "Nimm den Schluss zurück oder sieh nach, was sich geändert hat."
                )),
                vec![open.id.clone()],
            ),
        );
    }
    list
}
