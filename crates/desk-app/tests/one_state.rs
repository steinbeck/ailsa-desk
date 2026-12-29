//! Whatever leaves the app with a conclusion holds the entries this conclusion was drawn from, and whoever saves it learns that
//! there are later ones. Somebody who publishes a table from one file and the structure from another must not mix two states.
//! What no structure follows from, such as integrals and names, is that of today.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, session};
use desk_app::output::journal::{JournalText, Style};
use desk_app::output::{Export, content, report, save};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::model::{Conclusion, Link, LinkKind, LinkStatus, Range, SpectrumKind};
use desk_core::text::Text;
use serde_json::json;
use std::collections::BTreeMap;

const LATER: [&str; 2] =
    ["Entries were changed after the conclusion was drawn.", "Nach dem Schluss wurden Einträge geändert."];

fn says_so(text: Option<&Text>) -> bool {
    let said = |t: &Text| [t.en.contains(LATER[0]), t.de.contains(LATER[1])];
    let [en, de] = text.map_or([false; 2], said);
    assert_eq!(en, de, "{text:?}");
    en
}

/// Every output that shows a conclusion, with its name here. A new one does not compile until it has its place: what shows a
/// conclusion belongs into the list, what shows the stage as it is does not.
fn outputs(key: &str) -> Vec<(String, Export, &'static str)> {
    let mut all = vec![("shifts".to_owned(), Export::Shifts, "csv")];
    for style in [Style::Acs, Style::Rsc, Style::Wiley, Style::JNatProd] {
        all.push((format!("journal {style:?}"), Export::Journal { style, positions: true }, "txt"));
    }
    for key in [None, Some(key.to_owned())] {
        let name = |what: &str| format!("{what}{}", if key.is_some() { ", named" } else { "" });
        all.push((name("sdf"), Export::Structures { key: key.clone() }, "sdf"));
        all.push((name("smiles"), Export::Structures { key: key.clone() }, "smi"));
        all.push((name("nmredata"), Export::Nmredata { key: key.clone() }, "sdf"));
        all.push((name("drawing"), Export::Structure { key: key.clone() }, "svg"));
    }
    for (name, export, _) in &all {
        match export {
            Export::Shifts | Export::Journal { .. } | Export::Structures { .. } => {}
            Export::Nmredata { .. } | Export::Structure { .. } => {}
            // The report says it at its head and is looked at below; a picture shows a spectrum as it stands on the stage.
            Export::Report { .. } | Export::Picture { .. } => panic!("{name}"),
        }
    }
    all
}

/// The files, and which of them came with the sentence.
fn written(s: &Session, key: &str) -> (BTreeMap<String, String>, BTreeMap<String, bool>) {
    let (mut files, mut told) = (BTreeMap::new(), BTreeMap::new());
    for (name, export, ending) in outputs(key) {
        let Ok(bytes) = content(&s.app, &export, ending) else { continue };
        let path = s.folder.path().join(format!("out.{ending}"));
        let note = save(&s.app, &export, &path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "{name}");
        told.insert(name.clone(), says_so(note.as_ref()));
        files.insert(name, String::from_utf8(bytes).unwrap());
    }
    (files, told)
}

/// The text for journals as its window shows it, and whether the sentence stands beside it.
fn in_the_window(s: &Session) -> (String, bool) {
    let Reply::Json(text) = handle(&s.app, "journal_text", json!({ "style": "j_nat_prod" })).unwrap() else { panic!() };
    let text: JournalText = serde_json::from_value(text).unwrap();
    (text.text, text.notes.iter().any(|n| says_so(Some(&n.text))))
}

#[test]
fn every_output_holds_the_entries_of_the_conclusion() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through();
    s.conclude(&s.solve());
    let standing = || s.app.state().unwrap().all::<Conclusion>().find(|c| !c.withdrawn).cloned().unwrap();
    let key = standing().structure().unwrap();
    let ((then, told), window) = (written(&s, &key), in_the_window(&s));
    assert_eq!(then.len(), outputs(&key).len());
    assert!(told.values().all(|t| !t) && !window.1, "nothing was changed yet: {told:?}");
    let (reported, _) = report::report(&s.app).unwrap();

    // A correlation, a shift and with it the numbers of the list: each output holds at least one of them.
    let (c, h) = (s.atom(142.80).id, s.atom(107.20).id);
    let state = s.app.state().unwrap();
    let is = |l: &&Link| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b == [h.clone()];
    let links = vec![state.all::<Link>().find(is).unwrap().id.clone()];
    s.run(Command::LinksSet { links, status: Some(LinkStatus::Held), a: None, b: None, reach: None }).unwrap();
    let atom = s.atom(30.73).id;
    let shift = json!({ "cmd": "atoms.set", "args": { "atom": atom, "shift": 40.0 } });
    s.run(serde_json::from_value(shift).unwrap()).unwrap();
    s.run(Command::AtomsRenumber {}).unwrap();

    let ((now, told), shown) = (written(&s, &key), in_the_window(&s));
    let other: Vec<_> = then.iter().filter(|(name, text)| now.get(*name) != Some(text)).map(|(name, _)| name).collect();
    assert!(other.is_empty(), "these hold later entries than the conclusion: {other:?}");
    assert_eq!(shown.0, window.0);
    let silent: Vec<_> = told.iter().filter(|(_, told)| !**told).map(|(name, _)| name).collect();
    assert!(silent.is_empty() && shown.1, "these do not say that entries were changed: {silent:?}");
    let (still, _) = report::report(&s.app).unwrap();
    assert!(still.changed_since.is_some());
    assert_eq!((still.positions, still.correlations), (reported.positions, reported.correlations));

    // Without a conclusion each of them shows the entries as they are, and there is nothing to say about earlier ones. That they
    // all differ shows that the comparison above could have failed for each of them.
    s.run(Command::ConclusionWithdraw { conclusion: standing().id }).unwrap();
    let again = s.search();
    let (open, told) = written(&s, &key);
    let missing: Vec<_> = then.keys().filter(|name| !open.contains_key(*name)).collect();
    assert_eq!(missing, ["nmredata"], "a record needs a structure somebody named");
    let same: Vec<_> = open.iter().filter(|(name, text)| then.get(*name) == Some(text)).map(|(name, _)| name).collect();
    assert!(same.is_empty(), "these do not hold the present entries: {same:?}");
    assert!(told.values().all(|t| !t) && !in_the_window(&s).1, "{told:?}");

    // A new conclusion speaks of the new entries.
    s.conclude(&again);
    let (new, told) = written(&s, &standing().structure().unwrap());
    assert_eq!(new.len(), then.len());
    assert!(new["shifts"].contains("40.00") && new["journal Acs"].contains("40.0"), "{}", new["shifts"]);
    assert!(told.values().all(|t| !t) && !in_the_window(&s).1, "{told:?}");
}

fn ask(s: &Session, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Reply::Json(answer) = handle(&s.app, method, params).unwrap() else { panic!("{method}") };
    answer
}

/// Text in the style of the ACS with positions, and what stands beside it.
fn acs(s: &Session) -> (String, String) {
    let text = ask(s, "journal_text", json!({ "style": "acs", "positions": true }));
    let text: JournalText = serde_json::from_value(text).unwrap();
    (text.text, text.notes.iter().map(|n| n.text.en.clone()).collect::<Vec<_>>().join(" "))
}

/// First somebody concludes, then the text for journals asks for integrals and for the names of the literature. What they do then
/// has to arrive there, and it changes nothing the conclusion says.
#[test]
fn integrals_and_names_are_those_of_today() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through();
    s.conclude(&s.search());
    let standing = || s.app.state().unwrap().all::<Conclusion>().find(|c| !c.withdrawn).cloned().unwrap();
    let key = standing().structure().unwrap();
    let (bare, notes) = acs(&s);
    assert!(notes.contains("has not been integrated") && !bare.contains("(s, 3H"), "{notes} {bare}");

    let proton = s.spectrum(SpectrumKind::Proton).id;
    let ranges = s.run(Command::RangesDetect { spectrum: proton.clone(), min_snr: 8.0 }).unwrap();
    assert!(s.app.state().unwrap().all::<Range>().count() >= 8);
    for range in ranges {
        let _ = s.run(Command::RangesAnalyse { range });
    }
    s.run(Command::AtomsName { atom: s.atom(117.32).id, label: "C-3a".into() }).unwrap();
    s.run(serde_json::from_value(json!({ "cmd": "notes.add", "args": { "about": null, "text": "Done." } })).unwrap())
        .unwrap();
    // While C5 is there as well, C-5 is not the same position.
    s.run(Command::AtomsName { atom: s.atom(163.11).id, label: "C-5".into() }).unwrap();
    let (text, _) = acs(&s);
    assert!(text.contains("107.2 (C-5)") && !text.contains("163.1 (C-5)"), "{text}");
    ask(&s, "undo", json!({}));
    let unchanged = |what: &str| {
        assert_eq!(ask(&s, "conclusion.changed", json!(null)), json!(null), "{what}");
        assert_eq!(report::report(&s.app).unwrap().0.changed_since, None, "{what}");
        let (files, told) = written(&s, &key);
        assert!(told.values().all(|t| !t) && !in_the_window(&s).1, "{what}: {told:?}");
        // Without the conclusion everything shows the entries of today, and that has to be the same.
        s.run(Command::ConclusionWithdraw { conclusion: standing().id }).unwrap();
        let (open, _) = written(&s, &key);
        ask(&s, "undo", json!({}));
        let other: Vec<_> = open.iter().filter(|(name, text)| files.get(*name) != Some(text)).map(|f| f.0).collect();
        assert!(other.is_empty() && open.len() + 1 == files.len(), "{what}: {other:?}");
    };
    unchanged("integrals, a name and a note");
    let (text, notes) = acs(&s);
    assert!(text.contains("(s, 3H") && text.contains("117.3 (C-3a)"), "{text}");
    assert!(!notes.contains("has not been integrated") && !notes.contains(LATER[0]), "{notes}");
    // The sentences of the conclusion keep the name they were declared with, and the report says which one it is today.
    let (said, _) = report::report(&s.app).unwrap();
    let old = |t: &str| t.contains("C4") && !t.contains("Renamed since: C4 is now C-3a");
    let claims: Vec<_> = said.support.iter().chain(&said.open).map(|c| c.text.en.as_str()).collect();
    assert!(!claims.iter().any(|t| old(t)), "{claims:?}");

    // Another reference for all protons, and for the 1H spectrum alone. All signals move with it, those of multiplets as well.
    let methyl = |text: &str| -> f64 {
        let list = text.lines().next().unwrap();
        let before = list.split(" (s, 3H").next().unwrap();
        before.rsplit([' ', ',']).next().unwrap().parse().unwrap()
    };
    let reference = |spectrum, from: f64, to: f64, linked| {
        s.run(Command::SpectrumReference { spectrum, dimension: 0, from, to, linked }).unwrap();
    };
    let first = methyl(&text);
    reference(proton.clone(), 7.26, 7.36, true);
    unchanged("a reference for all protons");
    assert!((methyl(&acs(&s).0) - first - 0.1).abs() < 0.006, "{first} and {}", acs(&s).0);
    reference(proton, 7.36, 7.365, false);
    unchanged("a reference for the 1H spectrum alone");

    // With an entry that counts, the text holds the earlier one, and still the integrals and names of today.
    let named = || s.run(Command::AtomsName { atom: s.atom(163.11).id, label: "C-7a".into() }).unwrap();
    named();
    let (before, _) = acs(&s);
    assert!(before.contains("163.1 (C-7a)"), "{before}");
    ask(&s, "undo", json!({}));
    let atom = s.atom(30.73).id;
    let shift = json!({ "cmd": "atoms.set", "args": { "atom": atom, "shift": 40.0 } });
    s.run(serde_json::from_value(shift).unwrap()).unwrap();
    s.run(Command::AtomsRenumber {}).unwrap();
    named();
    let (after, notes) = acs(&s);
    assert_eq!(after, before);
    assert!(notes.contains(LATER[0]) && ask(&s, "conclusion.changed", json!(null)).is_u64(), "{notes}");
    ask(&s, "undo", json!({}));
    ask(&s, "undo", json!({}));
    ask(&s, "undo", json!({}));
    named();
    unchanged("everything taken back that counts");

    // A new reference for the carbons moves the shifts the candidates were ranked by.
    reference(s.spectrum(SpectrumKind::Carbon).id, 77.0, 78.0, true);
    let (moved, notes) = acs(&s);
    assert!(moved == before && notes.contains(LATER[0]), "{notes} {moved}");
}
