//! Judgements, conclusions and reviews.

use super::{Context, Done, Refusal, Result, find};
use crate::model::{
    Conclusion, ConclusionKind, Id, Judgement, Kind, Ranking, Review, ReviewVerdict, Statement, Verdict,
};
use crate::state::Transaction;
use crate::text;
use crate::text::Text;

/// SMILES of a candidate that appears in a ranking of this project.
fn known_candidate(tx: &Transaction<'_>, key: &str) -> Result<(Id, String)> {
    tx.all::<Ranking>()
        .into_iter()
        .rev()
        .find_map(|k| k.best.iter().find(|c| c.key == key).map(|c| (k.id.clone(), c.smiles.clone())))
        .ok_or_else(|| {
            Refusal::invalid(text!(
                "No ranking of this project contains the candidate {}.",
                "Keine Rangliste dieses Projekts enthält den Kandidaten {}.";
                key
            ))
        })
}

pub fn judge(tx: &mut Transaction<'_>, cx: &Context<'_>, key: &str, verdict: Option<Verdict>, reason: &str) -> Result {
    let known: Option<Judgement> = tx.all::<Judgement>().into_iter().find(|j| j.key == key).cloned();
    let Some(verdict) = verdict else {
        let known = known.ok_or_else(|| {
            Refusal::invalid(text!("This candidate has not been judged.", "Zu diesem Kandidaten gibt es kein Urteil."))
        })?;
        tx.remove(&known.id);
        return Ok(Done::new(text!("Took back the judgement on {}", "Urteil über {} zurückgenommen"; known.smiles)));
    };
    let (_, smiles) = known_candidate(tx, key)?;
    let id = known.map_or_else(|| tx.new_id(Kind::Judgement), |j| j.id);
    tx.put(Judgement {
        id: id.clone(),
        key: key.to_owned(),
        smiles: smiles.clone(),
        verdict,
        reason: reason.trim().to_owned(),
        origin: cx.origin(),
    });
    let text = match verdict {
        Verdict::Favoured => text!("Favoured {}", "{} bevorzugt"; smiles),
        Verdict::Rejected => text!("Rejected {}", "{} verworfen"; smiles),
    };
    Ok(Done::with(text, vec![id]))
}

fn check_statements(tx: &Transaction<'_>, statements: &[Statement]) -> Result<()> {
    for statement in statements {
        if statement.text.trim().is_empty() {
            return Err(Refusal::invalid(text!("A statement is empty.", "Eine Aussage ist leer.")));
        }
        if let Some(id) = statement.refs.iter().find(|id| !tx.exists(id)) {
            return Err(Refusal::not_found(id));
        }
    }
    Ok(())
}

pub fn declare(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    kind: ConclusionKind,
    key: &Option<String>,
    support: &[Statement],
    open: &[Statement],
) -> Result {
    check_statements(tx, support)?;
    check_statements(tx, open)?;
    let needs_key = kind == ConclusionKind::Proposal;
    let (ranking, smiles) = match key {
        Some(key) => {
            let (ranking, smiles) = known_candidate(tx, key)?;
            (Some(ranking), Some(smiles))
        }
        None if needs_key => {
            return Err(Refusal::invalid(text!(
                "A proposal has to name its candidate.",
                "Ein Vorschlag muss seinen Kandidaten nennen."
            )));
        }
        None => (tx.all::<Ranking>().last().map(|k| k.id.clone()), None),
    };
    if needs_key && support.iter().all(|s| s.refs.is_empty()) {
        return Err(Refusal::invalid(text!(
            "A proposal has to point to what supports it: name peaks, links or runs.",
            "Ein Vorschlag muss auf seine Stützen verweisen: Signale, Verknüpfungen oder Läufe nennen."
        )));
    }
    // Only one conclusion is current; earlier ones stay in the record as withdrawn.
    for mut earlier in tx.all::<Conclusion>().into_iter().filter(|c| !c.withdrawn).cloned().collect::<Vec<_>>() {
        earlier.withdrawn = true;
        tx.put(earlier);
    }
    let id = tx.new_id(Kind::Outcome);
    let text = match (kind, &smiles) {
        (ConclusionKind::Proposal, Some(s)) => text!("Proposed {}", "Vorschlag: {}"; s),
        (ConclusionKind::Undecided, _) => {
            text!("Undecided: several structures fit", "Unentschieden: mehrere Strukturen passen")
        }
        (ConclusionKind::NothingFits, _) => text!("No structure fits the data", "Keine Struktur passt zu den Daten"),
        _ => text!("The data are not sufficient", "Die Daten reichen nicht aus"),
    };
    tx.put(Conclusion {
        id: id.clone(),
        kind,
        key: key.clone(),
        smiles,
        ranking,
        support: support.to_vec(),
        open: open.to_vec(),
        withdrawn: false,
        origin: cx.origin(),
    });
    Ok(Done::with(text, vec![id]))
}

pub fn withdraw(tx: &mut Transaction<'_>, id: &Id) -> Result {
    let mut conclusion = find::<Conclusion>(tx, id)?;
    conclusion.withdrawn = true;
    tx.put(conclusion);
    Ok(Done::new(text!("Withdrew the conclusion", "Schluss zurückgezogen")))
}

pub fn review(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    of: &Id,
    verdict: ReviewVerdict,
    findings: &[Statement],
) -> Result {
    find::<Conclusion>(tx, of)?;
    check_statements(tx, findings)?;
    if verdict != ReviewVerdict::Holds && findings.is_empty() {
        return Err(Refusal::invalid(text!("Objections have to be stated.", "Einwände müssen genannt werden.")));
    }
    let id = tx.new_id(Kind::Review);
    tx.put(Review { id: id.clone(), of: of.clone(), verdict, findings: findings.to_vec(), origin: cx.origin() });
    let text = match verdict {
        ReviewVerdict::Holds => text!("Review: the attempt to refute it failed", "Prüfung: nicht widerlegt"),
        ReviewVerdict::Objections => text!("Review: objections remain", "Prüfung: Einwände bleiben"),
        ReviewVerdict::Refuted => text!("Review: contradicts the data", "Prüfung: widerspricht den Daten"),
    };
    Ok(Done::with(text, vec![id]))
}
