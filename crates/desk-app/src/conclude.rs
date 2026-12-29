//! What a conclusion could rest on and what it has to admit, worked out for a person to check and change.

use crate::app::App;
use crate::candidates::{Candidate, CandidateAtom};
use crate::checks::{self, Weight};
use crate::insight::name_of_link;
use crate::output::signals::{Paths, usual_reach};
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::Refusal;
use desk_core::model::named::Named;
use desk_core::model::{Actor, Conclusion, EngineRun, Id, Link, LinkKind, LinkStatus, Peak, Ranking, RunState};
use desk_core::problem_of::pose;
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

/// A sentence offered with the entities it rests on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Offered {
    pub text: Text,
    pub refs: Vec<Id>,
    /// Must not be left out: an objection, or the strongest rival.
    pub needed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Draft {
    pub support: Vec<Offered>,
    pub open: Vec<Offered>,
    /// The ranked search of the present entries a conclusion can refer to; none: it has to be made first.
    pub run: Option<Id>,
}

/// A ranked, finished search of exactly the present entries. A conclusion rests on it, not on the search that follows every
/// change, which gives up earlier.
pub(crate) fn current_run(state: &State) -> Option<Id> {
    let wanted = pose(state).fingerprint();
    state
        .all::<EngineRun>()
        .filter(|r| r.state == RunState::Done && r.problem == wanted && r.structures > 0)
        .filter(|r| state.all::<Ranking>().any(|k| k.run == r.id))
        .last()
        .map(|r| r.id.clone())
}

/// How the structure stands to the correlations used. Those longer than usual are named, even if that was allowed.
fn satisfied(state: &State, candidate: &Candidate, hmbc: &[&Link], cosy: &[&Link]) -> Text {
    let kinds: Vec<String> = [(hmbc.len(), "HMBC"), (cosy.len(), "COSY")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, kind)| format!("{n} {kind}"))
        .collect();
    let one = hmbc.len() + cosy.len() == 1;
    let (en, de) = (kinds.join(" and "), kinds.join(" und "));
    let paths = Paths::of(candidate);
    let long: Vec<String> = hmbc
        .iter()
        .chain(cosy)
        .filter_map(|l| {
            let bonds = paths.shortest(l)?;
            (bonds > usual_reach(l.kind)[1]).then(|| format!("{}: {bonds}", name_of_link(state, l)))
        })
        .collect();
    let mut words = if one {
        text!("It satisfies the one correlation used ({en}).", "Sie erfüllt die eine benutzte Korrelation ({de}).")
    } else {
        text!("It satisfies all correlations used: {en}.", "Sie erfüllt alle benutzten Korrelationen: {de}.")
    };
    if !long.is_empty() {
        let list = long.join(", ");
        words.en += &format!(" Longer than usual, as was allowed (number of bonds): {list}.");
        words.de += &format!(" Länger als üblich, wie es erlaubt war (Zahl der Bindungen): {list}.");
    }
    words
}

/// Declares a conclusion. The sentences the app offers for it are kept in both languages, so that a report can say them in
/// either; everything else stays as it was written.
pub fn declare(app: &Arc<App>, actor: &Actor, command: Command, why: Option<String>) -> Result<Receipt, Refusal> {
    let offered: Vec<Text> = match &command {
        Command::ConclusionDeclare { key, support, open, .. } => {
            let said: Vec<&str> = support.iter().chain(open).map(|s| s.text.as_str()).collect();
            let draft = crate::rpc::draft(app, key.as_deref()).ok();
            let all = draft.into_iter().flat_map(|d| d.support.into_iter().chain(d.open)).map(|o| o.text);
            all.filter(|t| said.contains(&t.en.as_str()) || said.contains(&t.de.as_str())).collect()
        }
        _ => Vec::new(),
    };
    app.change(|desk| {
        desk.run_with(actor, command, why, |tx, created| {
            for id in created {
                if let Some(mut conclusion) = tx.get::<Conclusion>(id).cloned() {
                    conclusion.both = offered;
                    tx.put(conclusion);
                    break;
                }
            }
        })
    })
}

/// The carbons a statement about shifts rests on, those that say most first, and the search they come from.
fn by_shift(c: &Candidate, says: impl Fn(&CandidateAtom) -> Option<f64>, run: Option<&Id>) -> Vec<Id> {
    let mut list: Vec<(&Id, f64)> = c.atoms.iter().filter_map(|a| Some((a.id.as_ref()?, says(a)?.abs()))).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    list.into_iter().map(|(id, _)| id.clone()).chain(run.cloned()).collect()
}

pub fn draft(app: &App, state: &State, result: &checks::Result<'_>, key: Option<&str>) -> Draft {
    let mut support = Vec::new();
    let mut open = Vec::new();
    let offer = |text: Text, refs: Vec<Id>, needed: bool| Offered { text, refs, needed };
    let run = current_run(state);
    let chosen = key.and_then(|name| result.ranked.items.iter().find(|c| c.is_called(name)));
    if let Some(c) = chosen {
        let used = |kind: LinkKind| -> Vec<&Link> {
            state.all::<Link>().filter(|l| l.kind == kind && l.status == LinkStatus::Used).collect()
        };
        let (hmbc, cosy) = (used(LinkKind::Hmbc), used(LinkKind::Cosy));
        // Structures of an engine that does not know the correlations satisfy them only by chance.
        if (!hmbc.is_empty() || !cosy.is_empty()) && result.stored.follows_entries() && !result.stored.by_hand {
            let refs = hmbc.iter().chain(&cosy).map(|l| l.id.clone()).collect();
            support.push(offer(satisfied(state, c, &hmbc, &cosy), refs, false));
        }
        let n = result.stored.candidates.len();
        if result.outcome.is_complete() {
            support.push(offer(
                if n == 1 {
                    text!(
                        "The search was complete: 1 structure satisfies the entries.",
                        "Die Suche war vollständig: 1 Struktur erfüllt die Einträge."
                    )
                } else {
                    text!(
                        "The search was complete: {n} structures satisfy the entries.",
                        "Die Suche war vollständig: {n} Strukturen erfüllen die Einträge."
                    )
                },
                run.iter().cloned().collect(),
                false,
            ));
        }
        // A bad fit is no support. The checks object to it.
        let ranked = result.ranked;
        let good = ranked.usual_mean.is_none_or(|u| c.mean.is_none_or(|m| m <= u))
            && ranked.usual_outside.is_none_or(|most| c.outside <= most);
        if let Some(mean) = c.mean.filter(|_| good) {
            let carbons = c.atoms.iter().filter(|a| a.element == "C").count();
            let over = if c.compared as usize == carbons {
                text!("over all {carbons} carbons", "über alle {carbons} Kohlenstoffe")
            } else {
                text!("over {} of its {carbons} carbons", "über {} ihrer {carbons} Kohlenstoffe"; c.compared)
            };
            let usual = result.ranked.usual_mean.map_or_else(
                || text!("", ""),
                |u| {
                    text!(
                        "; right structures of this size usually stay below {u:.1} ppm",
                        "; richtige Strukturen dieser Größe bleiben meist unter {u:.1} ppm"
                    )
                },
            );
            support.push(offer(
                Text::new(
                    format!("Its predicted 13C shifts deviate by {mean:.1} ppm on average {}{}.", over.en, usual.en),
                    format!(
                        "Ihre vorhergesagten 13C-Verschiebungen weichen im Mittel {} um {mean:.1} ppm ab{}.",
                        over.de, usual.de
                    ),
                ),
                by_shift(c, |a| a.deviation, run.as_ref()),
                false,
            ));
        }
    }
    let others = || result.ranked.items.iter().filter(|c| !key.is_some_and(|name| c.is_called(name)));
    if let (Some(c), Some(rival)) = (chosen, others().next()) {
        let mean = |c: &Candidate| c.mean.map_or_else(|| "–".to_owned(), |m| format!("{m:.1}"));
        // The order weighs all shifts together, so the smallest mean can stand further down. Both are rivals.
        let closest = others().filter(|c| c.mean.is_some()).min_by(|a, b| {
            let of = |c: &Candidate| c.mean.unwrap_or(f64::INFINITY);
            of(a).total_cmp(&of(b))
        });
        let more = closest.filter(|c| c.name() != rival.name() && c.mean < rival.mean).map_or_else(
            || text!(".", "."),
            |c| {
                text!(
                    ". The rival with the smallest mean deviation is {}, {} ppm.",
                    ". Der Rivale mit der kleinsten mittleren Abweichung ist {}, {} ppm.";
                    c.smiles, mean(c)
                )
            },
        );
        open.push(offer(
            Text::new(
                format!(
                    "Strongest rival by all 13C shifts together: {} with a mean deviation of {} ppm{}",
                    rival.smiles,
                    mean(rival),
                    more.en
                ),
                format!(
                    "Stärkster Rivale nach allen 13C-Verschiebungen zusammen: {} mit einer mittleren Abweichung von {} ppm{}",
                    rival.smiles,
                    mean(rival),
                    more.de
                ),
            ),
            // Where the two differ most is what decides between them.
            by_shift(
                c,
                |a| {
                    let there = rival.atoms.iter().find(|r| r.id == a.id && a.id.is_some())?;
                    a.observed.and(Some(a.predicted? - there.predicted?))
                },
                run.as_ref(),
            ),
            true,
        ));
    }
    let always = [checks::CheckKind::ConstitutionOnly, checks::CheckKind::Tried];
    let about = checks::Result { outcome: result.outcome, stored: result.stored, ranked: result.ranked, about: key };
    for check in checks::list(app, state, &about) {
        if check.weight != Weight::Note || always.contains(&check.kind) {
            open.push(offer(check.text, check.refs, check.weight == Weight::Objection));
        }
    }
    // A strong correlation that was struck out by hand is an open question for whoever reads the conclusion.
    let struck: Vec<&Link> = state
        .all::<Link>()
        .filter(|l| l.status == LinkStatus::Rejected && l.origin.is_decision())
        .filter(|l| l.peak.as_ref().and_then(|p| state.get::<Peak>(p)).and_then(|p| p.snr).is_some_and(|s| s > 30.0))
        .collect();
    for link in struck {
        let name = name_of_link(state, link);
        let why = if link.basis.is_empty() { text!("no reason given", "ohne Begründung") } else { link.basis.clone() };
        open.push(offer(
            Text::new(format!("Rejected: {name} ({}).", why.en), format!("Verworfen: {name} ({}).", why.de)),
            vec![link.id.clone()],
            false,
        ));
    }
    Draft { support, open, run }
}
