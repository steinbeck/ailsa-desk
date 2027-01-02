//! What has to be said beside a result: facts with place and next step, never a percentage of confidence.
//!
//! See `docs/PLAN.md`, section 4. The same list stands beside the candidates, in the report, and in what the AI and its
//! reviewer get. No entry in it is a confirmation: that nothing is listed only means that nothing was found.

use crate::app::App;
use crate::candidates::{Candidate, CandidateList};
use crate::output::signals::{Paths, reach, usual_reach};
use crate::search::StoredCandidates;
use case_engine::engine::Unable;
use case_engine::graph::Structure;
use case_engine::insight::{compare, next_evidence, support};
use case_engine::problem::{LinkKind as Kind, Statement};
use desk_core::model::named::Named;
use desk_core::model::{
    Atom, Bond, Conclusion, EngineRun, Fragment, FragmentUse, Hybrid, Id, Link, LinkKind, LinkStatus, Origin, Peak,
    PeakRole, Range, SearchOutcome, Spectrum, SpectrumKind,
};
use desk_core::problem_of::{LONG_RANGE_REACH, Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use ts_rs::TS;

/// So far a shift may lie from the signal it belongs to, in ppm: one digit less than the lists show is no other value.
const SAME_SHIFT: f64 = 0.1;

/// Best candidates the list looks at. The same number everywhere, so that panel, conclusion, report and AI say the same.
pub const LOOKED_AT: usize = 50;

/// Cross-peaks this many times above the noise are strong enough to need an explanation.
pub(crate) const STRONG: f64 = 15.0;

/// Cross-peaks this near to each other in the carbon dimension, in ppm, belong to one carbon.
pub(crate) const SAME_CARBON: f64 = 0.5;

/// A proton shift may lie this far from the middle of its cross-peak, in ppm.
const SAME_PROTON: f64 = 0.03;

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
    /// Lines for LSD added by hand took part in the search.
    LinesByHand,
    /// Somebody allowed used correlations to span more bonds than usual.
    LongerAllowed,
    /// The settings let correlations be longer than usual, and in this structure some are.
    LongerTolerated,
    /// Correlations fixed to fewer bonds than usual.
    ReachNarrowed,
    /// Double bonds at bridgeheads were left out.
    BredtApplied,
    /// The engine left entries aside.
    EntriesNotUsed,
    NothingFits,
    /// The structure concluded on does not satisfy the entries as they are now.
    ConclusionGone,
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
    OneAtomOff,
    UnknownSurroundings,
    /// Held back and longer than four bonds in the first candidate.
    HeldBackViolated,
    /// Held back and four bonds long there.
    HeldBackLong,
    CrossPeaksUnexplained,
    /// Correlations with strong cross-peaks that somebody rejected.
    StrongRejected,
    Ambiguous,
    /// Carbons without hydrogen that no used correlation reaches.
    Unreached,
    /// The shifts call for an aromatic ring and no candidate has one.
    AromaticMissing,
    /// An O–O bond or a ring of three or four atoms in the structure spoken of.
    RareGroup,
    Unsupported,
    Assumed,
    /// Atoms taken with their usual number of bonds although another one is common and possible, and nobody said so.
    BondsAssumed,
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
    /// Key of the structure spoken of, such as the one a conclusion names; none: the first of the list.
    pub about: Option<&'a str>,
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

fn capital(words: &str) -> String {
    let mut c = words.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

pub(crate) fn both(names: &[String]) -> (String, String) {
    (listed(names, "and", "more"), listed(names, "und", "weitere"))
}

struct View<'a> {
    state: &'a State,
    posed: Posed,
    result: &'a Result<'a>,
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

    /// The structure spoken of, and how it is called: English, German, and German after "bei".
    fn subject(&self) -> Option<(&Candidate, [String; 3])> {
        let items = &self.result.ranked.items;
        let wanted = self.result.about.and_then(|name| items.iter().position(|c| c.is_called(name))).unwrap_or(0);
        let names = if wanted == 0 {
            ["the first candidate".into(), "der erste Kandidat".into(), "beim ersten Kandidaten".into()]
        } else {
            let n = wanted + 1;
            [format!("candidate {n}"), format!("Kandidat {n}"), format!("bei Kandidat {n}")]
        };
        items.get(wanted).map(|c| (c, names))
    }

    /// The engine's record of a candidate of the list and the assignment that fits all entries best.
    fn found(&self, candidate: &Candidate) -> Option<(&case_engine::search::Candidate, &Structure)> {
        crate::candidates::found(self.result.stored, candidate)
    }
}

/// Everything that can be said about a result without searching again.
pub fn of(state: &State, result: &Result<'_>) -> Vec<Check> {
    let view = View { state, posed: pose(state), result };
    let mut list = Vec::new();
    // Whoever took the atoms back took the meaning of these structures with them.
    if !result.stored.candidates.is_empty() && result.stored.atoms.iter().any(|id| state.get::<Atom>(id).is_none()) {
        list.push(check(
            CheckKind::NothingFits,
            Weight::Objection,
            text!(
                "Atoms were removed after this search. Its structures belong to a list of atoms that no longer exists.",
                "Nach dieser Suche wurden Atome entfernt. Ihre Strukturen gehören zu einer Atomliste, die es nicht mehr gibt."
            ),
            Some(text!("Search again.", "Suche noch einmal.")),
            vec![],
        ));
        return list;
    }
    basis(&view, &mut list);
    conditions(&view, &mut list);
    completeness(&view, &mut list);
    if !result.stored.by_hand {
        bonds_assumed(&view, &mut list);
    }
    // A wrong shift may be why the fit is bad, or why it is good.
    shifts(&view, &mut list);
    fit(&view, &mut list);
    aromatic_missing(&view, &mut list);
    rare_groups(&view, &mut list);
    separation(&view, &mut list);
    // What follows compares the entries with the structures, atom by atom.
    if result.stored.follows_entries() {
        tolerance(&view, &mut list);
        long_range(&view, &mut list);
        evidence(&view, &mut list);
    }
    unreached(&view, &mut list);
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

/// What was imposed on the search beside the spectra, and what a person has to answer for.
fn conditions(view: &View<'_>, list: &mut Vec<Check>) {
    if view.result.stored.by_hand || !view.result.stored.follows_entries() {
        return;
    }
    let problem = &view.posed.problem;
    let lines = problem.extra_lsd.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ");
    if !lines.is_empty() {
        list.push(check(
            CheckKind::LinesByHand,
            Weight::Caution,
            text!(
                "Lines added to the LSD input by hand took part in the search: {lines}. The app does not check what they demand, and structures they exclude appear nowhere.",
                "Von Hand ergänzte Zeilen der LSD-Eingabe gingen in die Suche ein: {lines}. Die App prüft nicht, was sie verlangen, und was sie ausschließen, taucht nirgends auf."
            ),
            Some(text!("Search once without them.", "Suche einmal ohne sie.")),
            vec![],
        ));
    }
    let wider: Vec<&Link> =
        view.state.all::<Link>().filter(|l| l.status == LinkStatus::Used && reaches_further(l)).collect();
    if !wider.is_empty() {
        let names: Vec<String> =
            wider.iter().map(|l| format!("{}: {}", view.link(l), l.reach.unwrap_or_default()[1])).collect();
        let (en, de) = both(&names);
        let words = if let [_] = wider.as_slice() {
            text!(
                "One correlation used may span more bonds than usual, because somebody decided so: {en}. That needs a reason, such as a double bond or a W-shaped chain.",
                "Eine verwendete Korrelation darf über mehr Bindungen gehen als üblich, weil jemand das so entschieden hat: {de}. Das braucht einen Grund, etwa eine Doppelbindung oder eine W-Anordnung."
            )
        } else {
            text!(
                "{} correlations used may span more bonds than usual, because somebody decided so: {en}. Each needs a reason, such as a double bond or a W-shaped chain.",
                "{} verwendete Korrelationen dürfen über mehr Bindungen gehen als üblich, weil jemand das so entschieden hat: {de}. Jede braucht einen Grund, etwa eine Doppelbindung oder eine W-Anordnung.";
                wider.len()
            )
        };
        list.push(check(
            CheckKind::LongerAllowed,
            Weight::Caution,
            words,
            None,
            wider.iter().map(|l| l.id.clone()).collect(),
        ));
    }
    // Two rings and a double bond are the least that can break the rule.
    let unsaturation = case_engine::formula::Formula::parse(&view.state.sample().formula)
        .map_or(0, |f| f.unsaturation_doubled(i32::from(view.state.sample().charge)) / 2);
    if problem.bredt && unsaturation >= 3 && !view.result.stored.candidates.is_empty() {
        list.push(check(
            CheckKind::BredtApplied,
            Weight::Note,
            text!(
                "Structures with a double bond at a bridgehead were left out (Bredt's rule).",
                "Strukturen mit einer Doppelbindung am Brückenkopf blieben weg (Bredtsche Regel)."
            ),
            None,
            vec![],
        ));
    }
}

/// Whether somebody allowed a correlation to span more bonds than its kind usually does.
fn reaches_further(link: &Link) -> bool {
    link.reach.is_some_and(|r| r[1] > usual_reach(link.kind)[1])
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
    let stored = view.result.stored;
    if let Some(why) = &stored.unable {
        // Not a fault of the entries: it says what was not searched.
        let next = matches!(why, Unable::TooManyStatements { .. }).then(|| {
            text!(
                "Hold back correlations that say nothing new, for example between atoms whose bond is already entered.",
                "Halte Korrelationen zurück, die nichts Neues sagen, etwa zwischen Atomen, deren Bindung schon eingetragen ist."
            )
        });
        list.push(check(CheckKind::Incomplete, Weight::Objection, crate::reasons::unable(why), next, vec![]));
        if view.result.outcome == SearchOutcome::Refused {
            return;
        }
    }
    // Only as long as nothing was found: what counting excludes, no search can find.
    let impossible = if n == 0 && !stored.by_hand && stored.clash.is_empty() {
        crate::reasons::impossible(view.state, &view.posed)
    } else {
        Vec::new()
    };
    if (view.result.outcome == SearchOutcome::Refused || view.result.outcome.is_complete()) && !impossible.is_empty() {
        for (text, refs) in impossible {
            let next = text!(
                "Look at the entries this is about. One of them is wrong or too strict.",
                "Sieh Dir die Einträge an, um die es geht. Einer davon ist falsch oder zu streng."
            );
            list.push(check(CheckKind::NothingFits, Weight::Objection, text, Some(next), refs));
        }
    } else if view.result.outcome == SearchOutcome::Refused {
        list.push(check(
            CheckKind::NothingFits,
            Weight::Objection,
            text!(
                "LSD did not accept these entries, and the app does not know why. The input and what LSD said about it are in the record of the search.",
                "LSD hat diese Einträge nicht angenommen, und die App weiß nicht, warum. Die Eingabe und was LSD dazu sagt, stehen im Protokoll der Suche."
            ),
            Some(text!(
                "Lines you added yourself are the first thing to look at. Otherwise please report it: it is a fault of the app.",
                "Sieh zuerst nach Zeilen, die Du selbst ergänzt hast. Sonst melde es bitte: Es ist ein Fehler der App."
            )),
            vec![],
        ));
    } else if !view.result.outcome.is_complete() {
        let (en, de) = match view.result.outcome {
            SearchOutcome::TimeLimit => ("the time was up", "die Zeit war um"),
            SearchOutcome::SolutionLimit => {
                ("the largest number of assignments was reached", "die größte Zahl von Zuordnungen war erreicht")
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
        let text = if view.result.outcome == SearchOutcome::NotRun {
            text!(
                "Nothing was searched: the engine did not start.",
                "Es wurde nichts gesucht: Die Engine startete nicht."
            )
        } else {
            Text::new(
                format!("The search is incomplete: {en}. {}", found.en),
                format!("Die Suche ist unvollständig: {de}. {}", found.de),
            )
        };
        list.push(check(
            CheckKind::Incomplete,
            Weight::Objection,
            text,
            Some(match view.result.outcome {
                // Neither more entries nor more time help here.
                SearchOutcome::NotRun => text!(
                    "This is not about your entries. The program that searches is missing or cannot be started; installing the app again brings it back.",
                    "An Deinen Einträgen liegt es nicht. Das Programm, das sucht, fehlt oder lässt sich nicht starten; eine neue Installation der App bringt es zurück."
                ),
                SearchOutcome::Failed => text!(
                    "This is not about your entries. Search again; if it happens once more, please report it.",
                    "An Deinen Einträgen liegt es nicht. Such noch einmal; geschieht es wieder, melde es bitte."
                ),
                _ => text!(
                    "Add what the spectra still offer, or raise the limit.",
                    "Ergänze, was die Spektren noch hergeben, oder erhöhe die Grenze."
                ),
            }),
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

/// Sulfur with two bonds excludes every sulfone, and no spectrum used here would object.
fn bonds_assumed(view: &View<'_>, list: &mut Vec<Check>) {
    for statement in view.posed.problem.statements() {
        let Statement::Valence { element } = statement else { continue };
        let atoms = view.posed.atoms.iter().zip(&view.posed.problem.atoms);
        let unsaid: Vec<&Atom> = atoms
            .filter(|(_, spec)| spec.element == element && spec.charge == 0 && spec.or_valences.is_empty())
            .filter_map(|(id, _)| view.state.get::<Atom>(id))
            .filter(|a| a.valence.is_none())
            .collect();
        if unsaid.is_empty() {
            continue;
        }
        let (en, de) = both(&unsaid.iter().map(|a| a.label.clone()).collect::<Vec<_>>());
        let (what, usual) = (crate::bonds::left_out(&element), crate::bonds::usual(&element));
        let (was, wurde) = if unsaid.len() == 1 { ("was", "wurde") } else { ("were", "wurden") };
        list.push(check(
            CheckKind::BondsAssumed,
            Weight::Caution,
            Text::new(
                format!("{en} {was} taken with {usual} bonds: {}. The formula would allow it, and nobody has said that it is not so.", what.en),
                format!("{de} {wurde} mit {usual} Bindungen angenommen: {}. Die Summenformel ließe es zu, und niemand hat gesagt, dass es nicht so ist.", what.de),
            ),
            Some(text!(
                "Allow the other numbers of bonds as well, or enter that you know it.",
                "Lass auch die anderen Bindungszahlen zu oder trag ein, dass Du es weißt."
            )),
            unsaid.iter().map(|a| a.id.clone()).collect(),
        ));
    }
}

fn fit(view: &View<'_>, list: &mut Vec<Check>) {
    let Some((first, [name_en, name_de, by_de])) = view.subject() else { return };
    let (even_en, even_de) = if first.rank <= 1 {
        (format!("Even {name_en}"), format!("Selbst {name_de}"))
    } else {
        (capital(&name_en), name_de)
    };
    let ranked = view.result.ranked;
    if first.rank > 1
        && !first.tied
        && let (Some(best), Some(mean)) = (view.first().and_then(|c| c.mean), first.mean)
    {
        let subject_de = capital(&even_de);
        list.push(check(
            CheckKind::NotFirst,
            Weight::Objection,
            text!(
                "By all 13C shifts together another candidate comes first, with {best:.1} ppm on average. For {name_en} it is {mean:.1} ppm.",
                "Nach allen 13C-Verschiebungen zusammen steht ein anderer Kandidat vorn, mit {best:.1} ppm im Mittel. {subject_de} hat {mean:.1} ppm."
            ),
            Some(text!("Say what speaks for this one all the same.", "Sag, was trotzdem für diesen spricht.")),
            vec![],
        ));
    }
    let (Some(mean), Some(usual)) = (first.mean, ranked.usual_mean) else { return };
    let outside: Vec<&crate::candidates::CandidateAtom> = first.atoms.iter().filter(|a| a.outside).collect();
    let ids: Vec<Id> = outside.iter().filter_map(|a| a.id.clone()).collect();
    if fits_badly(first, ranked) {
        list.push(check(
            CheckKind::PoorFit,
            Weight::Objection,
            text!(
                "{even_en} fits the 13C shifts badly: {mean:.1} ppm on average, {} of {} carbons far off. Right structures of this size usually stay below {usual:.1} ppm. The right structure may not be in the list.",
                "{even_de} passt schlecht zu den 13C-Verschiebungen: im Mittel {mean:.1} ppm, {} von {} Kohlenstoffen weit daneben. Richtige Strukturen dieser Größe bleiben meist unter {usual:.1} ppm. Die richtige Struktur fehlt womöglich in der Liste.";
                first.outside, first.compared
            ),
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
                    "{name} is off in {name_en}: measured {seen:.1}, predicted {expected:.1} ppm. The mean is good, and one or two such carbons occur in right structures as well.",
                    "{name} liegt {by_de} daneben: gemessen {seen:.1}, vorhergesagt {expected:.1} ppm. Das Mittel ist gut, und ein oder zwei solche Kohlenstoffe kommen auch bei richtigen Strukturen vor."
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

/// Carbons between these shifts, in ppm, can belong to an aromatic ring.
const RING_CARBONS: [f64; 2] = [110.0, 160.0];
/// So many of them call for one. Four may be two C=C.
const RING_CARBONS_LEAST: usize = 6;

/// Carbons without hydrogen that no used correlation reaches and no entered bond holds. They can sit anywhere, so they multiply
/// the candidates, and nothing measured speaks for their place in the first one.
fn unreached(view: &View<'_>, list: &mut Vec<Check>) {
    let links: Vec<&Link> = view.state.all::<Link>().filter(|l| l.kind == LinkKind::Hmbc).collect();
    if !links.iter().any(|l| l.status == LinkStatus::Used) {
        return;
    }
    // Equivalent carbons share their signal: what leads to one leads to all of them.
    let class = |id: &Id| view.state.get::<Atom>(id).and_then(|a| a.equivalent.clone());
    let same = |a: &Id, b: &Id| a == b || class(a).is_some_and(|c| class(b) == Some(c));
    let reached = |id: &Id| links.iter().any(|l| l.status == LinkStatus::Used && l.a.iter().any(|a| same(a, id)));
    let is_carbon = |id: &Id| view.state.get::<Atom>(id).is_some_and(|a| a.element == "C");
    let bonded = |id: &Id| {
        let to_carbon = |b: &Bond| (b.a == *id && is_carbon(&b.b)) || (b.b == *id && is_carbon(&b.a));
        let required = |f: &&Fragment| f.mode == FragmentUse::Required;
        view.state.all::<Bond>().any(to_carbon)
            || view.state.all::<Fragment>().filter(required).any(|f| f.atoms.iter().any(|a| a.is.as_ref() == Some(id)))
    };
    let atoms = desk_core::exec::in_order(view.state.all::<Atom>().collect());
    let bare: Vec<&Atom> = atoms
        .into_iter()
        .filter(|a| a.element == "C" && a.hydrogens.allowed == [0] && !reached(&a.id) && !bonded(&a.id))
        .collect();
    if bare.is_empty() {
        return;
    }
    let name = |a: &Atom| a.shift.map_or_else(|| a.label.clone(), |s| format!("{} ({})", a.label, ppm(s)));
    let (en, de) = both(&bare.iter().map(|a| name(a)).collect::<Vec<_>>());
    let held: Vec<&&Link> =
        links.iter().filter(|l| l.status == LinkStatus::Held && bare.iter().any(|a| l.a.contains(&a.id))).collect();
    let next = if held.is_empty() {
        text!(
            "Look along this place in the HMBC once more, down to the noise.",
            "Sieh im HMBC noch einmal entlang dieser Stelle nach, bis ans Rauschen."
        )
    } else {
        let (en, de) = both(&held.iter().map(|l| view.link(l)).collect::<Vec<_>>());
        text!("Look first at what is held back there: {en}.", "Sieh Dir zuerst an, was dort zurückgehalten ist: {de}.")
    };
    let refs = bare.iter().map(|a| a.id.clone()).chain(held.iter().map(|l| l.id.clone())).collect();
    list.push(check(
        CheckKind::Unreached,
        Weight::Caution,
        if bare.len() == 1 {
            text!(
                "No used correlation leads to {en}, a carbon without hydrogen. It can sit anywhere the other entries leave room.",
                "Keine verwendete Korrelation führt zu {de}, einem Kohlenstoff ohne Wasserstoff. Er kann überall sitzen, wo die anderen Einträge Platz lassen."
            )
        } else {
            text!(
                "No used correlation leads to {en}, carbons without hydrogen. They can sit anywhere the other entries leave room.",
                "Keine verwendete Korrelation führt zu {de}, Kohlenstoffen ohne Wasserstoff. Sie können überall sitzen, wo die anderen Einträge Platz lassen."
            )
        },
        Some(next),
        refs,
    ));
}

/// The first candidate lies farther from the shifts than nearly all right structures of its size.
fn fits_badly(first: &Candidate, ranked: &CandidateList) -> bool {
    first.mean.zip(ranked.usual_mean).is_some_and(|(mean, usual)| mean > usual)
        || ranked.usual_outside.is_some_and(|most| first.outside > most)
}

/// The shifts call for an aromatic ring, no candidate has one, and the best of them fits badly: an entry may exclude it. Where a candidate
/// fits, its double bonds are somewhere else, as in a polyene or a quinone.
fn aromatic_missing(view: &View<'_>, list: &mut Vec<Check>) {
    let items = &view.result.ranked.items;
    if !items.first().is_some_and(|c| fits_badly(c, view.result.ranked)) {
        return;
    }
    let sample = view.state.sample();
    let twice = case_engine::formula::Formula::parse(&sample.formula)
        .map_or(0, |f| f.unsaturation_doubled(i32::from(sample.charge)));
    if items.is_empty() || twice < 8 || items.iter().any(|c| c.bonds.iter().any(|b| b.aromatic)) {
        return;
    }
    let [from, to] = RING_CARBONS;
    let atoms = desk_core::exec::in_order(view.state.all::<Atom>().collect());
    let in_range = |a: &&Atom| a.element == "C" && a.shift.is_some_and(|s| (from..=to).contains(&s));
    // =CH2 is never part of a ring.
    let may_be_in_ring = |a: &&Atom| a.hydrogens.allowed.iter().any(|h| *h < 2);
    let ring: Vec<&Atom> = atoms.into_iter().filter(in_range).filter(may_be_in_ring).collect();
    // A double bond takes up two sp2 carbons at most. What is left of the equivalents are rings; without one there is none to miss.
    let flat = view.state.all::<Atom>().filter(|a| a.element == "C" && a.hybrid.allowed == [Hybrid::Sp2]).count();
    let rings = i64::from(twice) / 2 - i64::try_from(flat.div_ceil(2)).unwrap_or(i64::MAX);
    if ring.len() < RING_CARBONS_LEAST || rings < 1 {
        return;
    }
    let all = items.len() >= view.result.stored.candidates.len();
    let (which_en, which_de) = if all {
        ("No candidate", "Kein Kandidat")
    } else {
        ("None of the best candidates", "Keiner der besten Kandidaten")
    };
    let n = ring.len();
    list.push(check(
        CheckKind::AromaticMissing,
        Weight::Caution,
        text!(
            "{which_en} has an aromatic ring, although {n} carbons lie between {from:.0} and {to:.0} ppm. An entry may exclude it.",
            "{which_de} hat einen aromatischen Ring, obwohl {n} Kohlenstoffe zwischen {from:.0} und {to:.0} ppm liegen. Womöglich schließt ihn ein Eintrag aus."
        ),
        Some(text!(
            "Search once with a longer correlation allowed, and look at the correlations between these carbons: couplings over four bonds occur in such rings.",
            "Suche einmal mit einer erlaubten längeren Korrelation und sieh Dir die Korrelationen zwischen diesen Kohlenstoffen an: In solchen Ringen gibt es Kopplungen über vier Bindungen."
        )),
        ring.iter().map(|a| a.id.clone()).collect(),
    ));
}

/// O–O bonds and rings of three or four atoms in the structure spoken of. They occur, but something should speak for them.
fn rare_groups(view: &View<'_>, list: &mut Vec<Check>) {
    let Some((first, [name_en, name_de, _])) = view.subject() else { return };
    let n = first.atoms.len();
    let mut near = vec![BTreeSet::new(); n];
    for bond in &first.bonds {
        let (a, b) = (bond.a as usize, bond.b as usize);
        if a < n && b < n {
            near[a].insert(b);
            near[b].insert(a);
        }
    }
    let name = |i: usize| {
        let atom = &first.atoms[i];
        atom.id.as_ref().map_or_else(|| atom.element.clone(), |id| view.label(id))
    };
    let mut found: Vec<Text> = Vec::new();
    let mut about: BTreeSet<usize> = BTreeSet::new();
    let is_oxygen = |i: usize| first.atoms[i].element == "O";
    for (a, around) in near.iter().enumerate() {
        for &b in around.iter().filter(|b| **b > a && is_oxygen(a) && is_oxygen(**b)) {
            found.push(text!("an O–O bond ({}–{})", "eine O–O-Bindung ({}–{})"; name(a), name(b)));
            about.extend([a, b]);
        }
    }
    // Each ring once: from its lowest atom, and the way round that begins with the lower neighbour.
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for (a, around) in near.iter().enumerate() {
        for &b in around.iter().filter(|b| **b > a) {
            for &c in near[b].iter().filter(|c| **c > a) {
                if c > b && near[c].contains(&a) {
                    rings.push(vec![a, b, c]);
                }
                for &d in near[c].iter().filter(|d| **d > b && **d != c) {
                    if near[d].contains(&a) {
                        rings.push(vec![a, b, c, d]);
                    }
                }
            }
        }
    }
    for ring in rings {
        let names = ring.iter().map(|i| name(*i)).collect::<Vec<_>>().join(", ");
        found.push(if ring.len() == 3 {
            text!("a ring of three atoms ({names})", "einen Ring aus drei Atomen ({names})")
        } else {
            text!("a ring of four atoms ({names})", "einen Ring aus vier Atomen ({names})")
        });
        about.extend(ring);
    }
    if found.is_empty() {
        return;
    }
    let en = listed(&found.iter().map(|t| t.en.clone()).collect::<Vec<_>>(), "and", "more");
    let de = listed(&found.iter().map(|t| t.de.clone()).collect::<Vec<_>>(), "und", "weitere");
    let (subject_en, subject_de) = (capital(&name_en), capital(&name_de));
    list.push(check(
        CheckKind::RareGroup,
        Weight::Caution,
        text!(
            "{subject_en} has {en}. That occurs but is rare, and the search takes it wherever the entries leave room.",
            "{subject_de} hat {de}. Das kommt vor, ist aber selten, und die Suche nimmt es überall, wo die Einträge Platz lassen."
        ),
        Some(text!(
            "Say which shift or correlation speaks for it, or look for the entry that forces it.",
            "Sag, welche Verschiebung oder Korrelation dafür spricht, oder suche den Eintrag, der es erzwingt."
        )),
        about.into_iter().filter_map(|i| first.atoms[i].id.clone()).collect(),
    ));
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

/// What is longer than usual only because the settings allow it, and what is held to less than usual.
fn tolerance(view: &View<'_>, list: &mut Vec<Check>) {
    let used = || view.state.all::<Link>().filter(|l| l.status == LinkStatus::Used && l.kind != LinkKind::OneBond);
    if view.posed.problem.long_range > 0
        && let Some((candidate, [name_en, _, by_de])) = view.subject()
    {
        let paths = Paths::of(candidate);
        // Those allowed one by one are named by a check of their own.
        let long: Vec<(&Link, u8)> = used()
            .filter(|l| !reaches_further(l))
            .filter_map(|l| Some((l, paths.shortest(l).filter(|b| *b > usual_reach(l.kind)[1])?)))
            .collect();
        if !long.is_empty() {
            let names: Vec<String> = long.iter().map(|(l, bonds)| format!("{}: {bonds}", view.link(l))).collect();
            let ((en, de), n) = (both(&names), long.len());
            list.push(check(
                CheckKind::LongerTolerated,
                Weight::Caution,
                text!(
                    "The settings let correlations span more bonds than usual, and in {name_en} {n} of those used do: {en}. Read as ordinary ones, they would exclude this structure.",
                    "Die Einstellungen lassen Korrelationen über mehr Bindungen gehen als üblich, und {by_de} tun das {n} der verwendeten: {de}. Als gewöhnliche gelesen, schlössen sie diese Struktur aus."
                ),
                Some(text!(
                    "Each needs a reason, such as a double bond or a W-shaped chain on the way.",
                    "Jede braucht einen Grund, etwa eine Doppelbindung oder eine W-Anordnung auf dem Weg."
                )),
                long.iter().map(|(l, _)| l.id.clone()).collect(),
            ));
        }
    }
    let narrow: Vec<&Link> = used()
        .filter(|l| l.reach.is_some_and(|r| r != usual_reach(l.kind) && r[1] <= usual_reach(l.kind)[1]))
        .collect();
    if !narrow.is_empty() {
        let bonds = |l: &&Link| match reach(l) {
            [from, to] if from == to => format!("{}: {from}", view.link(l)),
            [from, to] => format!("{}: {from}–{to}", view.link(l)),
        };
        let (en, de) = both(&narrow.iter().map(bonds).collect::<Vec<_>>());
        list.push(check(
            CheckKind::ReachNarrowed,
            Weight::Caution,
            text!(
                "Correlations held to fewer bonds than usual: {en}. No search with long-range couplings loosens them.",
                "Korrelationen, die auf weniger Bindungen festgelegt sind als üblich: {de}. Keine Suche mit Fernkopplungen lockert sie."
            ),
            None,
            narrow.iter().map(|l| l.id.clone()).collect(),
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
    let another =
        |r: &EngineRun| best(&r.id).zip(view.first()).is_some_and(|(there, here)| there.name() != here.name());
    let Some((allowed, run)) = tried.iter().find(|(_, r)| another(r)).or(tried.last()).copied() else {
        let wider: Vec<&Link> =
            view.state.all::<Link>().filter(|l| l.status == LinkStatus::Used && reaches_further(l)).collect();
        let words = if wider.is_empty() {
            text!(
                "All correlations used count as couplings over two or three bonds. Not yet searched is what else fits if one of them spans {LONG_RANGE_REACH} bonds.",
                "Alle verwendeten Korrelationen zählen als Kopplungen über zwei oder drei Bindungen. Noch nicht gesucht ist, was sonst passt, wenn eine davon über {LONG_RANGE_REACH} Bindungen geht."
            )
        } else {
            let (en, de) = both(&wider.iter().map(|l| view.link(l)).collect::<Vec<_>>());
            text!(
                "Except for {en}, all correlations used count as couplings over two or three bonds. Not yet searched is what else fits if another one spans {LONG_RANGE_REACH} bonds.",
                "Bis auf {de} zählen alle verwendeten Korrelationen als Kopplungen über zwei oder drei Bindungen. Noch nicht gesucht ist, was sonst passt, wenn noch eine über {LONG_RANGE_REACH} Bindungen geht."
            )
        };
        list.push(check(
            CheckKind::LongRangeNotTried,
            Weight::Caution,
            words,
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
    let (fit_en, verb_de, noun_de) = if more == 1 {
        ("more structure fits", "passt", "weitere Struktur")
    } else {
        ("more structures fit", "passen", "weitere Strukturen")
    };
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
        Some((there, here)) if there.name() != here.name() => (
            Weight::Objection,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} {fit_en}, and another one takes the first place.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, {verb_de} {more_de} {noun_de}, und eine andere steht an erster Stelle."
            ),
        ),
        // Among those found; others may come before it.
        Some(_) if !run.outcome.is_complete() => (
            Weight::Caution,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} {fit_en}. The first place stays the same as far as was searched.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, {verb_de} {more_de} {noun_de}. Der erste Platz bleibt derselbe, soweit gesucht wurde."
            ),
        ),
        Some(_) => (
            Weight::Note,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} {fit_en}. The first place stays the same.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, {verb_de} {more_de} {noun_de}. Der erste Platz bleibt derselbe."
            ),
        ),
        None => (
            Weight::Caution,
            text!(
                "If {en} {LONG_RANGE_REACH} bonds, {more_en} {fit_en}.",
                "{de} über {LONG_RANGE_REACH} Bindungen gehen, {verb_de} {more_de} {noun_de}."
            ),
        ),
    };
    let next = (allowed < crate::stability::MOST && run.outcome.is_complete()).then(|| {
        text!("Two long-range couplings have not been tried yet.", "Zwei Fernkopplungen sind noch nicht probiert.")
    });
    list.push(check(CheckKind::LongRangeChanges, weight, words, next, vec![run.id.clone()]));
}

fn evidence(view: &View<'_>, list: &mut Vec<Check>) {
    let Some((spoken_of, [name_en, name_de, by_de])) = view.subject() else { return };
    let Some((candidate, structure)) = view.found(spoken_of) else { return };
    let problem = &view.posed.problem;
    let held: Vec<case_engine::problem::LinkSpec> =
        problem.links.iter().filter(|l| !l.used && l.kind != Kind::OneBond).cloned().collect();
    // The lengths are those in the assignment that is shown, as in every table. A structure often allows several; where another
    // one would make a correlation short enough, it does not speak against the structure, and that is said.
    let paths = Paths::of(spoken_of);
    // Four bonds and more than four mean different things; each group is one entry, or the list would drown the rest.
    let mut four = Vec::new();
    let mut further = Vec::new();
    for row in compare(problem, &held, &[candidate]).links {
        let id = Id::from(row.id.as_str());
        let Some(link) = view.state.get::<Link>(&id) else { continue };
        let most = reach(link)[1];
        let Some(bonds) = paths.shortest(link).filter(|n| *n > most) else { continue };
        let otherwise = row.range.first().copied().flatten().is_some_and(|r| r.0 <= most);
        let name = view.link(link);
        let said = if bonds > LONG_RANGE_REACH { format!("{name}: {bonds}") } else { name.clone() };
        let group = if bonds > LONG_RANGE_REACH { &mut further } else { &mut four };
        group.push((said, id, otherwise.then_some(name)));
    }
    let elsewhere = |group: &[(String, Id, Option<String>)]| {
        let names: Vec<String> = group.iter().filter_map(|g| g.2.clone()).collect();
        if names.is_empty() {
            return Text::default();
        }
        let ((en, de), n) = (both(&names), names.len());
        let verb = if n == 1 { "wäre" } else { "wären" };
        text!(
            " With another assignment of the signals to the same structure, {n} of them would be short enough: {en}.",
            " Mit einer anderen Zuordnung der Signale zu derselben Struktur {verb} {n} davon kurz genug: {de}."
        )
    };
    if !further.is_empty() {
        let Text { en: more_en, de: more_de } = elsewhere(&further);
        let (names, refs): (Vec<String>, Vec<Id>) = further.into_iter().map(|g| (g.0, g.1)).unzip();
        let (en, de) = both(&names);
        list.push(check(
            CheckKind::HeldBackViolated,
            Weight::Caution,
            text!(
                "Correlations held back that span more than four bonds in {name_en}: {en}. They speak against it unless they are something else, such as an impurity or noise along a strong signal.{more_en}",
                "Zurückgehaltene Korrelationen, die {by_de} über mehr als vier Bindungen gehen: {de}. Sie sprechen gegen ihn, sofern sie nichts anderes sind, etwa eine Verunreinigung oder Rauschen entlang eines starken Signals.{more_de}"
            ),
            Some(text!("Look at these cross-peaks in the spectrum.", "Sieh Dir diese Kreuzsignale im Spektrum an.")),
            refs,
        ));
    }
    if !four.is_empty() {
        let Text { en: more_en, de: more_de } = elsewhere(&four);
        let (names, refs): (Vec<String>, Vec<Id>) = four.into_iter().map(|g| (g.0, g.1)).unzip();
        let (en, de) = both(&names);
        let n = names.len();
        list.push(check(
            CheckKind::HeldBackLong,
            Weight::Caution,
            if n == 1 {
                text!(
                    "1 correlation held back spans four bonds in {name_en}: {en}. That is possible, above all along double bonds or a W-shaped chain, but it needs such a reason.{more_en}",
                    "1 zurückgehaltene Korrelation geht {by_de} über vier Bindungen: {de}. Das kommt vor, vor allem entlang von Doppelbindungen oder in W-Anordnung, aber sie braucht so einen Grund.{more_de}"
                )
            } else {
                text!(
                    "{n} correlations held back span four bonds in {name_en}: {en}. That is possible, above all along double bonds or a W-shaped chain, but each of them needs such a reason.{more_en}",
                    "{n} zurückgehaltene Korrelationen gehen {by_de} über vier Bindungen: {de}. Das kommt vor, vor allem entlang von Doppelbindungen oder in W-Anordnung, aber jede davon braucht so einen Grund.{more_de}"
                )
            },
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
                "No correlation supports {en}; that was entered as given.",
                "Keine Korrelation stützt {de}; das wurde als gegeben eingetragen."
            )
        } else if !problem.extra_lsd.trim().is_empty() {
            text!(
                "No correlation leads over {en}. These bonds follow from the LSD lines added by hand or from what is left over.",
                "Über {de} führt keine Korrelation. Diese Bindungen ergeben sich aus den von Hand ergänzten LSD-Zeilen oder aus dem, was übrig bleibt."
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
        let names: Vec<String> = missing
            .iter()
            .map(|e| match e.kind {
                Kind::Cosy => format!("COSY H-{} – H-{}", view.name(e.b), view.name(e.a)),
                _ => format!("HMBC H-{} – {}", view.name(e.b), view.name(e.a)),
            })
            .collect();
        let (en, de) = both(&names);
        let n = missing.len();
        list.push(check(
            CheckKind::NotSeen,
            Weight::Note,
            if n == 1 {
                text!(
                    "1 coupling over two or three bonds that {name_en} should have was not noted: {en}. This is a hint only; small couplings give no signal.",
                    "1 Kopplung über zwei oder drei Bindungen, die {name_de} haben müsste, ist nicht verzeichnet: {de}. Das ist nur ein Hinweis; kleine Kopplungen geben kein Signal."
                )
            } else {
                text!(
                    "{n} couplings over two or three bonds that {name_en} should have were not noted: {en}. This is a hint only; small couplings give no signal.",
                    "{n} Kopplungen über zwei oder drei Bindungen, die {name_de} haben müsste, sind nicht verzeichnet: {de}. Das ist nur ein Hinweis; kleine Kopplungen geben kein Signal."
                )
            },
            None,
            missing.iter().take(4).flat_map(|e| [e.a, e.b]).filter_map(|i| view.atom(i).cloned()).collect::<BTreeSet<_>>().into_iter().collect(),
        ));
    }
}

/// Strong cross-peaks that a person or an AI took for no correlation. The search knows nothing of them.
fn rejected(view: &View<'_>, links: &[&Link], list: &mut Vec<Check>) {
    let strong = |l: &Link| {
        let peak = l.peak.as_ref().and_then(|p| view.state.get::<Peak>(p));
        peak.is_some_and(|p| p.role == PeakRole::Signal && p.hint.is_none() && p.snr.is_some_and(|s| s >= STRONG))
    };
    let mut out: Vec<&&Link> = links
        .iter()
        .filter(|l| {
            l.status == LinkStatus::Rejected && l.kind != LinkKind::OneBond && l.origin.is_decision() && strong(l)
        })
        .collect();
    if out.is_empty() {
        return;
    }
    let snr = |l: &Link| l.peak.as_ref().and_then(|p| view.state.get::<Peak>(p)?.snr).unwrap_or_default();
    out.sort_by(|a, b| snr(b).total_cmp(&snr(a)));
    let names: Vec<String> = out.iter().map(|l| format!("{}: {:.0}", view.link(l), snr(l))).collect();
    let (en, de) = both(&names);
    let words = if let [_] = out.as_slice() {
        text!(
            "One correlation with a strong cross-peak was rejected (times the noise): {en}. The search knows nothing of it, so more structures may be left than the spectra allow.",
            "Eine Korrelation mit starkem Kreuzsignal wurde verworfen (mal Rauschen): {de}. Die Suche weiß nichts davon; womöglich bleiben mehr Strukturen, als die Spektren zulassen."
        )
    } else {
        text!(
            "{} correlations with strong cross-peaks were rejected (times the noise): {en}. The search knows nothing of them, so more structures may be left than the spectra allow.",
            "{} Korrelationen mit starken Kreuzsignalen wurden verworfen (mal Rauschen): {de}. Die Suche weiß nichts davon; womöglich bleiben mehr Strukturen, als die Spektren zulassen.";
            out.len()
        )
    };
    // With a reason for each it is a decision to know of; without one it may be a slip.
    let reasons = out.iter().all(|l| l.basis.is_written());
    list.push(check(
        CheckKind::StrongRejected,
        if reasons { Weight::Note } else { Weight::Caution },
        words,
        Some(text!(
            "Look at them again. Hold back what may span four bonds; what is noise needs that as its reason.",
            "Sieh sie Dir noch einmal an. Halte zurück, was über vier Bindungen gehen kann; was Rauschen ist, braucht das als Grund."
        )),
        out.iter().map(|l| l.id.clone()).collect(),
    ));
}

/// Whether the list has both a carbon and a proton where a cross-peak lies.
fn has_atoms(state: &State, peak: &Peak) -> bool {
    let [carbon, proton] = peak.at.as_slice() else { return false };
    let near = |a: &Atom| a.element == "C" && a.shift.is_some_and(|s| (s - carbon).abs() < SAME_CARBON);
    state.all::<Atom>().any(near)
        && state.all::<Atom>().flat_map(|a| &a.proton_shifts).any(|s| (s - proton).abs() < SAME_PROTON)
}

/// Cross-peaks at one carbon shift.
struct Row<'a> {
    at: f64,
    peaks: Vec<&'a Peak>,
    /// A line of the 13C spectrum there that belongs to no atom, whatever it was taken for.
    line: Option<f64>,
}

/// Cross-peaks by carbon shift: first where the 13C spectrum has a line left over, then where most protons agree.
fn rows<'a>(state: &State, peaks: &[&'a Peak]) -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = Vec::new();
    for peak in peaks {
        let Some(at) = peak.at.first() else { continue };
        match rows.iter_mut().find(|r| (r.at - at).abs() < SAME_CARBON) {
            Some(row) => row.peaks.push(peak),
            None => rows.push(Row { at: *at, peaks: vec![peak], line: None }),
        }
    }
    let taken: HashSet<&Id> = state.all::<Atom>().filter_map(|a| a.peak.as_ref()).collect();
    let carbon = |p: &Peak| {
        state.get::<Spectrum>(&p.spectrum).is_some_and(|s| matches!(s.kind, SpectrumKind::Carbon | SpectrumKind::Apt))
    };
    let left: Vec<f64> = state
        .all::<Peak>()
        .filter(|p| carbon(p) && !taken.contains(&p.id))
        .filter_map(|p| p.at.first().copied())
        .collect();
    for row in &mut rows {
        row.at = row.peaks.iter().filter_map(|p| p.at.first()).sum::<f64>() / row.peaks.len() as f64;
        let away = |x: &f64| (x - row.at).abs();
        row.line = left.iter().copied().filter(|x| away(x) < SAME_CARBON).min_by(|a, b| away(a).total_cmp(&away(b)));
    }
    rows.sort_by_key(|r| std::cmp::Reverse((r.line.is_some(), r.peaks.len())));
    rows
}

/// `4 at 117.3 ppm (protons at 7.31, 6.64, 2.86 and 2.66 ppm)`: the shift the missing carbon would have.
fn by_carbon(rows: &[Row<'_>]) -> (String, String) {
    let name = |Row { at, peaks: row, .. }: &Row<'_>| {
        let mut protons: Vec<f64> = row.iter().filter_map(|p| p.at.get(1).copied()).collect();
        protons.sort_by(|a, b| b.total_cmp(a));
        let (en, de) = both(&protons.iter().map(|x| ppm(*x)).collect::<Vec<_>>());
        let (n, one) = (row.len(), row.len() == 1);
        (
            format!("{n} at {at:.1} ppm ({} at {en} ppm)", if one { "proton" } else { "protons" }),
            format!("{n} bei {at:.1} ppm ({} bei {de} ppm)", if one { "Proton" } else { "Protonen" }),
        )
    };
    let (en, de): (Vec<String>, Vec<String>) = rows.iter().map(name).unzip();
    (listed(&en, "and", "more"), listed(&de, "und", "weitere"))
}

fn where_to_look(rows: &[Row<'_>]) -> Text {
    match rows.iter().find_map(|r| r.line).map(ppm) {
        Some(line) => text!(
            "The 13C spectrum has a line at {line} ppm that belongs to no atom. Look whether it is the missing carbon.",
            "Das 13C-Spektrum hat bei {line} ppm eine Linie, die zu keinem Atom gehört. Sieh nach, ob sie der fehlende Kohlenstoff ist."
        ),
        None => text!(
            "Compare them with the weak lines of the 13C spectrum.",
            "Vergleiche sie mit den schwachen Linien des 13C-Spektrums."
        ),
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
    let (missing, unlinked): (Vec<&Peak>, Vec<&Peak>) = lost.into_iter().partition(|p| !has_atoms(view.state, p));
    if !missing.is_empty() {
        let rows = rows(view.state, &missing);
        let (en, de) = by_carbon(&rows);
        // One proton alone, at a place where the 13C spectrum shows nothing, may well be noise.
        let agree = rows.iter().any(|r| r.line.is_some() || r.peaks.len() > 1);
        list.push(check(
            CheckKind::CrossPeaksUnexplained,
            if agree { Weight::Caution } else { Weight::Note },
            text!(
                "Strong cross-peaks belong to no atom of the list: {en}. A carbon may be missing, often a quaternary one.",
                "Starke Kreuzsignale gehören zu keinem Atom der Liste: {de}. Womöglich fehlt ein Kohlenstoff, oft ein quartärer."
            ),
            Some(where_to_look(&rows)),
            missing.iter().map(|p| p.id.clone()).collect(),
        ));
    }
    if !unlinked.is_empty() {
        let (en, de) = by_carbon(&rows(view.state, &unlinked));
        list.push(check(
            CheckKind::CrossPeaksUnexplained,
            Weight::Caution,
            text!(
                "Strong cross-peaks fit atoms of the list, but no correlation was entered for them: {en}.",
                "Starke Kreuzsignale passen zu Atomen der Liste, aber keine Korrelation ist dafür eingetragen: {de}."
            ),
            Some(text!(
                "Have the correlations proposed again, or mark what is none as an artefact.",
                "Lass die Korrelationen noch einmal vorschlagen, oder markiere als Artefakt, was keine ist."
            )),
            unlinked.iter().map(|p| p.id.clone()).collect(),
        ));
    }
    // Equivalent atoms share the signal: whichever it is, it says the same.
    let several = |side: &[Id]| {
        let class = |id: &Id| view.state.get::<Atom>(id).and_then(|a| a.equivalent.clone());
        side.len() > 1
            && !side.first().and_then(class).is_some_and(|c| side.iter().all(|id| class(id).as_ref() == Some(&c)))
    };
    let open: Vec<&&Link> =
        links.iter().filter(|l| l.status == LinkStatus::Used && (several(&l.a) || several(&l.b))).collect();
    if !open.is_empty() {
        let (en, de) = both(&open.iter().map(|l| view.link(l)).collect::<Vec<_>>());
        list.push(check(
            CheckKind::Ambiguous,
            Weight::Caution,
            if open.len() == 1 {
                text!(
                    "1 correlation fits several atoms and leaves that open: {en}.",
                    "1 Korrelation passt zu mehreren Atomen und lässt das offen: {de}."
                )
            } else {
                text!(
                    "{} correlations fit several atoms and leave that open: {en}.",
                    "{} Korrelationen passen zu mehreren Atomen und lassen das offen: {de}.";
                    open.len()
                )
            },
            None,
            open.iter().map(|l| l.id.clone()).collect(),
        ));
    }
    rejected(view, &links, list);
    let sample = view.state.sample();
    if !sample.formula.is_empty() && sample.exact_mass.is_none() {
        let by = match sample.formula_origin {
            Some(Origin::Ai { .. }) => text!("The AI entered the formula", "Die Summenformel stammt von der KI"),
            _ if sample.formula_file.is_some() => {
                text!(
                    "The formula comes from a file beside the data",
                    "Die Summenformel stammt aus einer Datei neben den Daten"
                )
            }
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
        Some(Entity::Link(l)) if l.kind != LinkKind::OneBond => Some(l.clone()),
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

/// The list for the interface, the report and the AI. Unless another structure is named, it is about the one somebody concluded
/// on, or else about the first.
pub fn list(app: &App, state: &State, result: &Result<'_>) -> Vec<Check> {
    let concluded = state.all::<Conclusion>().filter(|c| !c.withdrawn).last();
    let named = concluded.and_then(Conclusion::structure);
    let about = result.about.or(named.as_deref());
    let result = &Result { outcome: result.outcome, stored: result.stored, ranked: result.ranked, about };
    let mut list = of(state, result);
    if !result.stored.candidates.is_empty() {
        let place = list.iter().position(|c| c.kind == CheckKind::ConstitutionOnly).unwrap_or(list.len());
        if let Some(tried) = tried(app, state) {
            list.insert(place, tried);
        }
    }
    // A conclusion that names a candidate no longer in the list hangs in the air. A list cut short may just not show it.
    let items = &result.ranked.items;
    let whole = if items.is_empty() {
        result.outcome == SearchOutcome::NoSolution
    } else {
        items.len() >= result.ranked.total as usize && result.outcome.is_complete()
    };
    if whole
        && let Some(open) = concluded
        && let Some(name) = &named
        && items.iter().all(|c| !c.is_called(name))
    {
        list.insert(
            0,
            check(
                CheckKind::ConclusionGone,
                Weight::Objection,
                text!(
                    "The structure of the conclusion is no longer among the candidates.",
                    "Die Struktur des Schlusses ist nicht mehr unter den Kandidaten."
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
