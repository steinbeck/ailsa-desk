//! What a conclusion could rest on and what it has to admit, worked out for a person to check and change.

use crate::candidates::Candidate;
use crate::checks::{self, Weight};
use crate::insight::name_of_link;
use desk_core::model::{EngineRun, Id, Link, LinkKind, LinkStatus, Peak, Ranking, RunState};
use desk_core::problem_of::pose;
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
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

/// A ranked, finished search of exactly the present entries.
fn current_run(state: &State) -> Option<Id> {
    let wanted = pose(state).fingerprint();
    state
        .all::<EngineRun>()
        .filter(|r| r.state == RunState::Done && r.problem == wanted && r.structures > 0)
        .filter(|r| state.all::<Ranking>().any(|k| k.run == r.id))
        .last()
        .map(|r| r.id.clone())
}

pub fn draft(app: &crate::app::App, state: &State, result: &checks::Result<'_>, key: Option<&str>) -> Draft {
    let mut support = Vec::new();
    let mut open = Vec::new();
    let offer = |text: Text, refs: Vec<Id>, needed: bool| Offered { text, refs, needed };
    let run = current_run(state);
    let chosen = key.and_then(|k| result.ranked.items.iter().find(|c| c.key == k));
    if let Some(c) = chosen {
        let used = |kind: LinkKind| -> Vec<&Link> {
            state.all::<Link>().filter(|l| l.kind == kind && l.status == LinkStatus::Used).collect()
        };
        let (hmbc, cosy) = (used(LinkKind::Hmbc), used(LinkKind::Cosy));
        if !hmbc.is_empty() || !cosy.is_empty() {
            let refs = hmbc.iter().chain(&cosy).map(|l| l.id.clone()).collect();
            let posed = pose(state);
            let drawn = crate::candidates::found(result.stored, c);
            let long = drawn.map(|(_, s)| checks::stretched(state, &posed, s)).unwrap_or_default();
            // That some of them hold only as long ones belongs into the same sentence.
            let names = |word: &str| {
                let one = |(_, name, bonds): &(Id, String, u8)| format!("{name} ({bonds} {word})");
                long.iter().map(one).collect::<Vec<_>>().join(", ")
            };
            let but = if long.is_empty() {
                text!(".", ".")
            } else {
                Text::new(
                    format!(", {} of them only over more bonds than usual: {}.", long.len(), names("bonds")),
                    format!(", {} davon nur über mehr Bindungen als üblich: {}.", long.len(), names("Bindungen")),
                )
            };
            support.push(offer(
                Text::new(
                    format!("It satisfies all {} HMBC and {} COSY correlations used{}", hmbc.len(), cosy.len(), but.en),
                    format!(
                        "Sie erfüllt alle {} benutzten HMBC- und {} COSY-Korrelationen{}",
                        hmbc.len(),
                        cosy.len(),
                        but.de
                    ),
                ),
                refs,
                false,
            ));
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
                run.iter().cloned().collect(),
                false,
            ));
        }
    }
    let others = || result.ranked.items.iter().filter(|c| Some(c.key.as_str()) != key);
    if let (Some(_), Some(rival)) = (chosen, others().next()) {
        let mean = |c: &Candidate| c.mean.map_or_else(|| "–".to_owned(), |m| format!("{m:.1}"));
        // The order weighs all shifts together, so the smallest mean can stand further down. Both are rivals.
        let closest = others().filter(|c| c.mean.is_some()).min_by(|a, b| {
            let of = |c: &Candidate| c.mean.unwrap_or(f64::INFINITY);
            of(a).total_cmp(&of(b))
        });
        let more = closest.filter(|c| c.key != rival.key && c.mean < rival.mean).map_or_else(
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
            run.iter().cloned().collect(),
            true,
        ));
    }
    // The structure in question decides what has to be admitted, not the first of the list.
    let always = [checks::CheckKind::ConstitutionOnly, checks::CheckKind::Tried];
    for check in checks::list_about(app, state, result, key) {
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
