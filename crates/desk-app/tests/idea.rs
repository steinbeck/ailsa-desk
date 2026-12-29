//! A structure of one's own, tested against the entries of the example. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_ai::{Call, Tools};
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::idea::{Drawn, Idea, IdeaVerdict, test};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Id, Link, LinkKind, LinkStatus};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The structure published with the data, and the one the misleading weak peak leads to.
const RIGHT: &str = "CC1CCC2(C)C(=O)c3ccoc3CC12C";
const WRONG: &str = "CC1CCC2(C)C(=O)c3occc3CC12C";

fn ready() -> Option<Session> {
    let s = session();
    if s.app.places.lsd.is_none() || s.app.places.chem.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "LSD or the chemistry service is missing");
        eprintln!("skipped: LSD or the chemistry service is missing");
        return None;
    }
    s.work_through();
    Some(s)
}

fn ask(s: &Session, text: &str) -> Result<Idea, Refusal> {
    test(&s.app, &s.app.state().unwrap(), &Drawn::Text(text.into()))
}

/// The HMBC correlation of a proton with a carbon.
fn hmbc(s: &Session, carbon: f64, proton_on: f64) -> Id {
    let (c, h) = (s.atom(carbon).id, s.atom(proton_on).id);
    let state = s.app.state().unwrap();
    state.all::<Link>().find(|l| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b.contains(&h)).unwrap().id.clone()
}

fn set(s: &Session, link: &Id, status: LinkStatus) {
    let command = Command::LinksSet { links: vec![link.clone()], status: Some(status), a: None, b: None, reach: None };
    s.run(command).unwrap();
}

fn listed(s: &Session) {
    s.app.live.once(&s.app);
    let end = Instant::now() + Duration::from_secs(30);
    while s.app.live.now().is_none() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_right_structure_is_found_and_a_misleading_peak_is_named() {
    let Some(s) = ready() else { return };
    // Nothing is listed yet, but whether it fits does not depend on that.
    let before = ask(&s, RIGHT).unwrap();
    assert_eq!((before.verdict, before.structure.rank, before.total), (IdeaVerdict::Fits, 0, 0));
    listed(&s);
    let idea = ask(&s, RIGHT).unwrap();
    assert_eq!((idea.verdict, idea.structure.rank), (IdeaVerdict::Among, 1));
    assert!(idea.total > 1 && idea.against.is_empty());
    // 1.93 ppm in the evaluation by hand, with the same predictor.
    let mean = idea.structure.mean.unwrap();
    assert!((mean - 1.93).abs() < 0.06 && idea.first_mean == Some(mean), "{mean}");
    assert!(idea.structure.atoms.iter().all(|a| a.id.is_some()));
    // Written another way it is the same structure.
    assert_eq!(ask(&s, " O=C1c2ccoc2CC2(C)C(C)CCC12C ").unwrap().structure.key, idea.structure.key);

    // 2.66 / 107.20: a coupling over four bonds, taken for an ordinary one.
    let misleading = hmbc(&s, 107.20, 29.43);
    set(&s, &misleading, LinkStatus::Used);
    listed(&s);
    let idea = ask(&s, RIGHT).unwrap();
    assert_eq!((idea.verdict, idea.at_least, idea.complete), (IdeaVerdict::Excluded, 1, true));
    let [group] = &idea.against[..] else { panic!("{:?}", idea.against) };
    assert_eq!(group.iter().map(|a| a.id.as_ref().unwrap()).collect::<Vec<_>>(), [&misleading]);
    assert_eq!((group[0].bonds, group[0].reach), (Some(4), Some([2, 3])));
    assert!(group[0].text.en.contains("107."), "{}", group[0].text.en);
    // It fits the shifts as well as before, and better than anything in the list.
    assert!((idea.structure.mean.unwrap() - mean).abs() < 0.01);
    let (first, lowest) = (idea.first_mean.unwrap(), idea.lowest_mean.unwrap());
    assert!(first >= lowest && lowest > 3.0, "{first} {lowest}");
    assert_eq!(ask(&s, WRONG).unwrap().verdict, IdeaVerdict::Among);
}

#[test]
fn what_is_no_such_structure_is_said_in_words() {
    let Some(s) = ready() else { return };
    let idea = ask(&s, "CC1CCC2(C)C(=O)c3ccoc3CC12").unwrap();
    assert_eq!(idea.verdict, IdeaVerdict::OtherAtoms);
    let said: Vec<&str> = idea.differences.iter().map(|d| d.de.as_str()).collect();
    assert_eq!(said, ["C: 13 in Deiner Struktur, 14 hier", "H: 16 in Deiner Struktur, 18 hier"]);
    assert!(idea.structure.mean.is_none() && idea.structure.atoms.len() == 15);
    // Its isomer with the methyl group elsewhere has the right atoms, but the correlations are against it.
    let isomer = ask(&s, "CC1CCC2(C)C(=O)c3ccoc3CC2C1").unwrap();
    assert!(isomer.verdict == IdeaVerdict::Excluded && isomer.at_least > 1 && isomer.structure.mean.is_some());
    assert_eq!(isomer.against[0].len(), isomer.at_least as usize);
    let texts = [("", "Enter"), ("C1CC", "can be read"), ("CC(C)(C)(C)C", "can be read"), ("CCO.Cl", "several")];
    for (text, word) in texts {
        let refusal = ask(&s, text).unwrap_err();
        assert!(refusal.code == "invalid" && refusal.text.en.contains(word), "{text}: {refusal}");
    }
    let drawn = json!({ "mol": {
        "atoms": [{ "id": 7, "element": "C", "h": 3 }, { "id": 9, "element": "O", "h": 1 }],
        "bonds": [{ "a": 7, "b": 9, "order": 1 }] } });
    let drawn: Drawn = serde_json::from_value(drawn).unwrap();
    assert_eq!(test(&s.app, &s.app.state().unwrap(), &drawn).unwrap().verdict, IdeaVerdict::OtherAtoms);
    // The sentences the chemistry service has of its own are there in both languages.
    for (text, en, de) in [
        ("InChI=1S/nonsense", "the InChI cannot be read", "Der InChI lässt sich nicht lesen"),
        ("C1CC(", "the SMILES cannot be read", "Das SMILES lässt sich nicht lesen"),
    ] {
        let said = ask(&s, text).unwrap_err().text;
        assert!(said.en.contains(en) && said.de.contains(de) && !said.de.contains(en), "{said:?}");
    }
}

#[test]
fn an_ai_asks_the_same_question() {
    let Some(s) = ready() else { return };
    let actor = Actor::Ai { run: "ai1".into(), model: "test".into() };
    let tools = CaseTools::new(Arc::clone(&s.app), actor, Access::Review);
    let misleading = hmbc(&s, 107.20, 29.43);
    set(&s, &misleading, LinkStatus::Used);
    let said = tools.call("hypothesis", json!({ "structure": RIGHT }), &Call::alone());
    assert!(!said.is_error, "{}", said.text);
    assert!(said.text.contains("The entries exclude it"), "{}", said.text);
    assert!(said.text.contains(misleading.as_str()) && said.text.contains("spans 4 bonds, allowed are 2 to 3"));
    let wrong = tools.call("hypothesis", json!({ "structure": "C1CC" }), &Call::alone());
    assert!(wrong.is_error);
}
