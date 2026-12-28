//! Judgements, conclusions, reviews and agreements.

use super::{Context, Done, Refusal, Result, find};
use crate::model::{
    Conclusion, ConclusionKind, Consent, DataKind, Id, Judgement, Kind, Ranking, Review, ReviewVerdict, Statement,
    Verdict,
};
use crate::state::Transaction;
use crate::text;
use crate::text::Text;

/// A candidate that appears in a ranking of this project.
struct Candidate {
    ranking: Id,
    smiles: String,
    /// `candidate 1 of 6 (1.9 ppm)`: its place at this moment, for the record. Few people read a SMILES.
    called: Text,
}

fn known_candidate(tx: &Transaction<'_>, key: &str) -> Result<Candidate> {
    tx.all::<Ranking>()
        .into_iter()
        .rev()
        .find_map(|k| {
            let c = k.best.iter().find(|c| c.key == key)?;
            let called = text!(
                "candidate {} of {} ({:.1} ppm)", "Kandidat {} von {} ({:.1} ppm)"; c.rank, k.total, c.mean_deviation
            );
            Some(Candidate { ranking: k.id.clone(), smiles: c.smiles.clone(), called })
        })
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
    let Candidate { smiles, called, .. } = known_candidate(tx, key)?;
    let id = known.map_or_else(|| tx.new_id(Kind::Judgement), |j| j.id);
    tx.put(Judgement {
        id: id.clone(),
        key: key.to_owned(),
        smiles,
        verdict,
        reason: reason.trim().to_owned(),
        origin: cx.origin(),
    });
    let text = match verdict {
        Verdict::Favoured => Text::new(format!("Favoured {}", called.en), format!("{} bevorzugt", called.de)),
        Verdict::Rejected => Text::new(format!("Rejected {}", called.en), format!("{} verworfen", called.de)),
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
    let (ranking, smiles, called) = match key {
        Some(key) => {
            let c = known_candidate(tx, key)?;
            (Some(c.ranking), Some(c.smiles), Some(c.called))
        }
        None if needs_key => {
            return Err(Refusal::invalid(text!(
                "A proposal has to name its candidate.",
                "Ein Vorschlag muss seinen Kandidaten nennen."
            )));
        }
        None => (tx.all::<Ranking>().last().map(|k| k.id.clone()), None, None),
    };
    if needs_key && support.iter().all(|s| s.refs.is_empty()) {
        return Err(Refusal::invalid(text!(
            "A proposal has to point to what supports it: name peaks, links or runs.",
            "Ein Vorschlag muss auf seine Stützen verweisen: Signale, Korrelationen oder Läufe nennen."
        )));
    }
    // Only one conclusion is current; earlier ones stay in the record as withdrawn.
    for mut earlier in tx.all::<Conclusion>().into_iter().filter(|c| !c.withdrawn).cloned().collect::<Vec<_>>() {
        earlier.withdrawn = true;
        tx.put(earlier);
    }
    let id = tx.new_id(Kind::Outcome);
    let text = match (kind, &called) {
        (ConclusionKind::Proposal, Some(c)) => Text::new(format!("Proposed {}", c.en), format!("Vorschlag: {}", c.de)),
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
        both: Vec::new(),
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

/// Takes down an agreement with the mark of the app that was told. `own` tells which of the earlier ones came from the same
/// app: such a one is renewed, those of others stay beside it.
pub fn consent(
    tx: &mut Transaction<'_>,
    (recipient, address): (&str, &str),
    kinds: &[DataKind],
    mark: &str,
    own: &dyn Fn(&Consent) -> bool,
) -> Result {
    let (recipient, address) = (recipient.trim(), address.trim());
    if recipient.is_empty() || address.is_empty() || kinds.is_empty() {
        return Err(Refusal::invalid(text!(
            "An agreement needs a recipient, an address and what is sent.",
            "Eine Zustimmung braucht Empfänger, Adresse und das, was gesendet wird."
        )));
    }
    let mut kinds = kinds.to_vec();
    kinds.sort_unstable();
    kinds.dedup();
    let same = |c: &&Consent| c.address == address && c.recipient == recipient && own(c);
    let earlier = tx.all::<Consent>().into_iter().find(same).map(|c| c.id.clone());
    let id = earlier.unwrap_or_else(|| tx.new_id(Kind::Consent));
    let words: Vec<Text> = kinds.iter().map(|k| k.text()).collect();
    let en: Vec<&str> = words.iter().map(|t| t.en.as_str()).collect();
    let de: Vec<&str> = words.iter().map(|t| t.de.as_str()).collect();
    let text = Text::new(
        format!("Agreed that {recipient} ({address}) receives: {}", en.join(", ")),
        format!("Zugestimmt, dass {recipient} ({address}) erhält: {}", de.join(", ")),
    );
    let (recipient, address, mark) = (recipient.to_owned(), address.to_owned(), mark.to_owned());
    tx.put(Consent { id: id.clone(), recipient, address, kinds, mark });
    Ok(Done::with(text, vec![id]))
}

pub fn consent_withdraw(tx: &mut Transaction<'_>, id: &Id) -> Result {
    let consent = find::<Consent>(tx, id)?;
    tx.remove(id);
    Ok(Done::new(text!(
        "Withdrew the agreement to send data to {}", "Zustimmung zurückgezogen, Daten an {} zu senden"; consent.recipient
    )))
}
