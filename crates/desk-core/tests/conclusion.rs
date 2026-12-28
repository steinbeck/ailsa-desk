//! What the record says about judgements and conclusions: a place and a figure, not a SMILES.
#![allow(clippy::unwrap_used)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::exec::Done;
use desk_core::model::{Actor, Conclusion, ConclusionKind, Kind, Origin, Ranked, Ranking, Sample, Statement, Verdict};
use desk_core::store::Store;
use desk_core::text::Text;

fn ranked(rank: u32, key: &str, smiles: &str, mean_deviation: f64) -> Ranked {
    Ranked {
        rank,
        key: key.into(),
        smiles: smiles.into(),
        mean_deviation,
        largest_deviation: 5.0,
        largest_at: None,
        support: 0.0,
        tied: false,
    }
}

#[test]
fn the_record_names_a_candidate_by_place_and_deviation() {
    let mut desk = Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-12-28T12:00:00Z".into())).unwrap();
    let me = Actor::Human;
    let sample = Command::SampleSet { formula: Some("C2H6O".into()), charge: None, solvent: None, exact_mass: None };
    desk.run(&me, sample, None).unwrap();
    desk.record(&Actor::App, Command::AppRecord { what: "ranking".into() }, None, |tx| {
        let (id, run) = (tx.new_id(Kind::Ranking), tx.new_id(Kind::Run));
        tx.put(Ranking {
            id,
            run,
            predictor: "test".into(),
            solvent: None,
            best: vec![ranked(1, "ETHANOL", "CCO", 1.94), ranked(2, "ETHER", "COC", 12.5)],
            total: 2,
            origin: Origin::computed("rank", ""),
        });
        Ok(Done::new(Text::same("ranked")))
    })
    .unwrap();

    let judge =
        Command::CandidatesJudge { key: "ETHER".into(), verdict: Some(Verdict::Rejected), reason: String::new() };
    let said = desk.run(&me, judge, None).unwrap().text;
    assert_eq!(
        (said.en.as_str(), said.de.as_str()),
        ("Rejected candidate 2 of 2 (12.5 ppm)", "Kandidat 2 von 2 (12.5 ppm) verworfen")
    );

    let because = Statement { text: "all shifts fit".into(), refs: vec!["sample".into()] };
    let declare = Command::ConclusionDeclare {
        kind: ConclusionKind::Proposal,
        key: Some("ETHANOL".into()),
        support: vec![because],
        open: vec![],
    };
    let said = desk.run(&me, declare, None).unwrap().text;
    assert_eq!(
        (said.en.as_str(), said.de.as_str()),
        ("Proposed candidate 1 of 2 (1.9 ppm)", "Vorschlag: Kandidat 1 von 2 (1.9 ppm)")
    );
    // The structure itself stays in the entry, for programs and the report.
    assert_eq!(desk.state().all::<Conclusion>().next().unwrap().smiles.as_deref(), Some("CCO"));
    assert_eq!(desk.state().get::<Sample>(&"sample".into()).unwrap().formula, "C2H6O");
}
