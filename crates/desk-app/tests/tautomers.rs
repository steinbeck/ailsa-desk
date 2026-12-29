//! 2-Pyridone and 2-hydroxypyridine have one standard InChIKey and are two structures. Whatever is said about one of them has to
//! stay with it: conclusion, judgement, report, export and what an AI asks. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session, settled};
use desk_ai::{Call, Tools};
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::candidates::{Candidate, CandidateList};
use desk_app::output::html::{Paper, document};
use desk_app::output::report::report;
use desk_app::output::{Export, content};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::model::{Actor, Conclusion, Hybrid, Id, Judgement, Ranking};
use desk_core::text::Language;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PYRIDONE: &str = "O=c1cccc[nH]1";
const HYDROXYPYRIDINE: &str = "Oc1ccccn1";

/// The ring is given; open is only whether the hydrogen sits on nitrogen or oxygen. Ranked, in the record.
fn two_tautomers() -> Option<(Session, Vec<Candidate>)> {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return None;
    }
    let formula = Some("C5H5NO".into());
    s.run(Command::SampleSet { formula, charge: None, solvent: None, exact_mass: None }).unwrap();
    let atom = |element: &str, shift: Option<f64>, hydrogens: Vec<u8>, hybrid: Vec<Hybrid>| -> Id {
        let element = element.into();
        let add = Command::AtomsAdd { element, shift, hydrogens, hybrid, proton_shifts: vec![], peak: None };
        s.run(add).unwrap().remove(0)
    };
    let ring: Vec<Id> = [(165.0, 0), (120.4, 1), (141.6, 1), (106.7, 1), (135.2, 1)]
        .map(|(shift, h)| atom("C", Some(shift), vec![h], vec![Hybrid::Sp2]))
        .into();
    let open = vec![Hybrid::Sp2, Hybrid::Sp3];
    let (n, o) = (atom("N", None, vec![0, 1], open.clone()), atom("O", None, vec![0, 1], open));
    let mut bonds: Vec<(Id, Id)> = ring.windows(2).map(|w| (w[0].clone(), w[1].clone())).collect();
    bonds.extend([(ring[4].clone(), n.clone()), (n, ring[0].clone()), (ring[0].clone(), o)]);
    for (a, b) in bonds {
        s.run(Command::BondsAdd { a, b }).unwrap();
    }
    let run = s.run(Command::SearchStart { long_range: None }).unwrap().remove(0);
    let end = Instant::now() + Duration::from_secs(60);
    while s.app.is_busy_with(&run) || !s.app.state().unwrap().all::<Ranking>().any(|k| k.run == run) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    settled(&s);
    let list: CandidateList = serde_json::from_value(ask(&s, "candidates", json!({ "most": 50 })).unwrap()).unwrap();
    Some((s, list.items))
}

fn ask(s: &Session, method: &str, params: Value) -> Result<Value, String> {
    match handle(&s.app, method, params) {
        Ok(Reply::Json(value)) => Ok(value),
        Ok(Reply::Data(..)) => panic!("no data expected"),
        Err(refusal) => Err(refusal.text.en),
    }
}

fn run(s: &Session, cmd: &str, args: Value) -> Result<Value, String> {
    ask(s, "run", json!({ "command": { "cmd": cmd, "args": args } }))
}

fn name(c: &Candidate) -> String {
    format!("{} {}", c.key, c.smiles)
}

fn conclude(s: &Session, name: &str) -> Result<Value, String> {
    let draft = ask(s, "conclusion.draft", json!({ "key": name }))?;
    let take = |list: &Value| -> Vec<Value> {
        list.as_array().unwrap().iter().map(|o| json!({ "text": o["text"]["en"], "refs": o["refs"] })).collect()
    };
    let (support, open) = (take(&draft["support"]), take(&draft["open"]));
    run(s, "conclusion.declare", json!({ "kind": "proposal", "key": name, "support": support, "open": open }))?;
    Ok(draft)
}

/// Hydrogens on nitrogen and oxygen, as they are drawn.
fn mobile(c: &Candidate) -> [u8; 2] {
    ["N", "O"].map(|e| c.atoms.iter().find(|a| a.element == e).unwrap().h)
}

#[test]
fn each_of_two_tautomers_can_be_concluded_on() {
    let Some((s, both)) = two_tautomers() else { return };
    assert_eq!(both.len(), 2, "{both:?}");
    assert_eq!(both[0].key, both[1].key, "or this test shows nothing");
    let mut smiles: Vec<&str> = both.iter().map(|c| c.smiles.as_str()).collect();
    smiles.sort_unstable();
    assert_eq!(smiles, [PYRIDONE, HYDROXYPYRIDINE]);

    for (chosen, other) in [(&both[1], &both[0]), (&both[0], &both[1])] {
        let draft = conclude(&s, &name(chosen)).unwrap();
        assert!(draft["open"].to_string().contains(&format!("{} with a mean", other.smiles)), "{draft}");
        let state = s.app.state().unwrap();
        let standing = state.all::<Conclusion>().find(|c| !c.withdrawn).unwrap();
        assert_eq!((standing.key.as_ref(), standing.smiles.as_ref()), (Some(&chosen.key), Some(&chosen.smiles)));

        let (report, _) = report(&s.app).unwrap();
        let shown = report.structure.unwrap();
        assert_eq!((&shown.smiles, mobile(&shown)), (&chosen.smiles, mobile(chosen)));
        assert_eq!(report.place, Some([chosen.rank, 2]));
        assert_eq!(report.rival.unwrap().candidate.smiles, other.smiles);
        let printed = document(&s.app, Language::En, Paper::A4).unwrap();
        let fact = |c: &Candidate| printed.contains(&format!("<code>{}</code>", c.smiles));
        assert!(fact(chosen) && !fact(other), "{}", chosen.smiles);

        let file = |export: Export| String::from_utf8(content(&s.app, &export, "sdf").unwrap()).unwrap();
        let record = file(Export::Nmredata { key: None });
        assert!(record.contains(&chosen.smiles) && !record.contains(&other.smiles), "{record}");
        let named = file(Export::Structures { key: Some(name(other)) });
        assert!(named.contains(&other.smiles) && !named.contains(&chosen.smiles), "{named}");
    }
}

#[test]
fn judgements_stay_apart_and_nobody_guesses() {
    let Some((s, both)) = two_tautomers() else { return };
    for (c, verdict) in both.iter().zip(["favoured", "rejected"]) {
        run(&s, "candidates.judge", json!({ "key": name(c), "verdict": verdict, "reason": verdict })).unwrap();
    }
    let judged = || -> Vec<(String, String)> {
        let state = s.app.state().unwrap();
        state.all::<Judgement>().map(|j| (j.smiles.clone(), j.reason.clone())).collect()
    };
    let expected = |c: &Candidate, reason: &str| (c.smiles.clone(), reason.to_owned());
    assert_eq!(judged(), [expected(&both[0], "favoured"), expected(&both[1], "rejected")]);

    // The InChIKey alone names both.
    let key = &both[0].key;
    let judge = |verdict: Value| run(&s, "candidates.judge", json!({ "key": key, "verdict": verdict, "reason": "" }));
    for refused in [judge(json!("favoured")), judge(Value::Null), conclude(&s, key)] {
        let words = refused.unwrap_err();
        assert!(both.iter().all(|c| words.contains(&name(c))), "{words}");
    }
    assert!(content(&s.app, &Export::Structures { key: Some(key.clone()) }, "sdf").is_err());

    // One is taken back, the other stays; now the InChIKey is enough to name it.
    run(&s, "candidates.judge", json!({ "key": name(&both[0]), "verdict": null, "reason": "" })).unwrap();
    assert_eq!(judged(), [expected(&both[1], "rejected")]);
    judge(Value::Null).unwrap();
    assert!(judged().is_empty());
}

#[test]
fn an_ai_can_name_each_of_them() {
    let Some((s, both)) = two_tautomers() else { return };
    let actor = Actor::Ai { run: "ai1".into(), model: "test".into() };
    let tools = CaseTools::new(Arc::clone(&s.app), actor, Access::Solve);
    let call = |tool: &str, input: Value| tools.call(tool, input, &Call::alone());
    let listed = call("result.look", json!({}));
    assert!(!listed.is_error && listed.text.contains("Tautomers share an InChIKey"), "{}", listed.text);
    for c in &both {
        let one = call("candidate.look", json!({ "key": name(c) }));
        assert!(!one.is_error && one.text.starts_with(&format!("Candidate {}\n", name(c))), "{}", one.text);
    }
    let unclear = call("candidate.look", json!({ "key": both[0].key }));
    assert!(unclear.is_error && unclear.text.contains(PYRIDONE) && unclear.text.contains(HYDROXYPYRIDINE));
    let compared = call("compare.look", json!({ "keys": [name(&both[0]), name(&both[1])] }));
    assert!(!compared.is_error, "{}", compared.text);
}
