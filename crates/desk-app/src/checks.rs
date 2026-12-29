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
use desk_core::model::{
    Atom, Conclusion, EngineRun, Id, Link, LinkStatus, Origin, Peak, PeakRole, SearchOutcome, Spectrum, SpectrumKind,
};
use desk_core::problem_of::{LONG_RANGE_REACH, Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use ts_rs::TS;

/// Best candidates the list looks at. The same number everywhere, so that panel, conclusion, report and AI say the same.
pub const LOOKED_AT: usize = 50;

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
    /// Lines for LSD added by hand took part in the search.
    LinesByHand,
    /// Somebody allowed used correlations to span more bonds than usual.
    LongerAllowed,
    /// Double bonds at bridgeheads were left out.
    BredtApplied,
    /// The engine left entries aside.
    EntriesNotUsed,
    NothingFits,
    PoorFit,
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
    Ambiguous,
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
        let wanted = self.result.about.and_then(|key| items.iter().position(|c| c.key == key)).unwrap_or(0);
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
    fit(&view, &mut list);
    separation(&view, &mut list);
    // What follows compares the entries with the structures, atom by atom.
    if result.stored.follows_entries() {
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
                ("the largest number of solutions was reached", "die größte Lösungszahl war erreicht")
            }
            SearchOutcome::CombinationLimit => {
                ("not every open alternative was searched", "nicht jede offene Alternative wurde durchsucht")
            }
            SearchOutcome::Cancelled => ("it was stopped", "sie wurde angehalten"),
            _ => ("it did not run properly", "sie lief nicht richtig"),
        };
        list.push(check(
            CheckKind::Incomplete,
            Weight::Objection,
            if n == 1 {
                text!(
                    "The search is incomplete: {en}. The one structure found is not all that fits.",
                    "Die Suche ist unvollständig: {de}. Die eine gefundene Struktur ist nicht alles, was passt."
                )
            } else {
                text!(
                    "The search is incomplete: {en}. The {n} structures found are not all that fit.",
                    "Die Suche ist unvollständig: {de}. Die {n} gefundenen Strukturen sind nicht alle, die passen."
                )
            },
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
    let (Some(mean), Some(usual)) = (first.mean, ranked.usual_mean) else { return };
    let outside: Vec<&crate::candidates::CandidateAtom> = first.atoms.iter().filter(|a| a.outside).collect();
    let ids: Vec<Id> = outside.iter().filter_map(|a| a.id.clone()).collect();
    let too_many = ranked.usual_outside.is_some_and(|most| first.outside > most);
    if mean > usual || too_many {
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
        text!(
            "Look for a {kind} correlation between H-{b} and {a}: if it is there, {k} of them drop out.",
            "Suche nach einer {kind}-Korrelation zwischen H-{b} und {a}: Gibt es sie, fallen {k} davon weg."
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
        let wider: Vec<&Link> =
            view.state.all::<Link>().filter(|l| l.status == LinkStatus::Used && reaches_further(l)).collect();
        let words = if wider.is_empty() {
            text!(
                "All correlations used count as couplings over two or three bonds. Not yet searched is what else fits if one of them spans {LONG_RANGE_REACH}.",
                "Alle verwendeten Korrelationen zählen als Kopplungen über zwei oder drei Bindungen. Noch nicht gesucht ist, was sonst passt, wenn eine davon über {LONG_RANGE_REACH} geht."
            )
        } else {
            let (en, de) = both(&wider.iter().map(|l| view.link(l)).collect::<Vec<_>>());
            text!(
                "Except for {en}, all correlations used count as couplings over two or three bonds. Not yet searched is what else fits if another one spans {LONG_RANGE_REACH}.",
                "Bis auf {de} zählen alle verwendeten Korrelationen als Kopplungen über zwei oder drei Bindungen. Noch nicht gesucht ist, was sonst passt, wenn noch eine über {LONG_RANGE_REACH} geht."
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
        Some((there, here)) if there.key != here.key => (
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
            lost.iter().map(|p| p.at.iter().rev().map(|x| ppm(*x)).collect::<Vec<_>>().join("/")).collect();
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

/// How often correlations were switched and searches run on the way. Trying until one structure is left proves nothing.
fn tried(app: &App) -> Option<Check> {
    let (switched, runs) = app
        .with_desk(|desk| {
            let mut switched = BTreeSet::new();
            let mut runs = 0u32;
            for entry in desk.journal().entries() {
                match entry.command.known() {
                    Some(desk_core::command::Command::LinksSet { links, status: Some(_), .. }) => {
                        switched.extend(links.clone())
                    }
                    Some(desk_core::command::Command::SearchStart { .. }) => runs += 1,
                    _ => {}
                }
            }
            Ok((switched, runs))
        })
        .ok()?;
    if switched.len() < 3 {
        return None;
    }
    let n = switched.len();
    Some(check(
        CheckKind::Tried,
        Weight::Note,
        text!(
            "{n} correlations were switched on, off or held back on the way (searches started: {runs}). A result found by trying needs a reason for each of them.",
            "Unterwegs wurden {n} Korrelationen ein- oder ausgeschaltet oder zurückgehalten (gestartete Suchen: {runs}). Ein Ergebnis, das durch Ausprobieren entstand, braucht für jede einen Grund."
        ),
        None,
        switched.into_iter().collect(),
    ))
}

/// The list for the interface, the report and the AI.
pub fn list(app: &App, state: &State, result: &Result<'_>) -> Vec<Check> {
    let mut list = of(state, result);
    if !result.stored.candidates.is_empty() {
        let place = list.iter().position(|c| c.kind == CheckKind::ConstitutionOnly).unwrap_or(list.len());
        if let Some(tried) = tried(app) {
            list.insert(place, tried);
        }
    }
    // A conclusion that names a candidate no longer in the list hangs in the air.
    if let Some(open) = state.all::<Conclusion>().filter(|c| !c.withdrawn).last()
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
