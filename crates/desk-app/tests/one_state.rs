//! Whatever leaves the app with a conclusion holds the entries this conclusion was drawn from, and whoever saves it learns that
//! there are later ones. Somebody who publishes a table from one file and the structure from another must not mix two states.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, session};
use desk_app::output::journal::{JournalText, Style};
use desk_app::output::{Export, content, report, save};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::model::{Conclusion, Link, LinkKind, LinkStatus};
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

    // A correlation, a shift and a name: each output holds at least one of them.
    let (c, h) = (s.atom(142.80).id, s.atom(107.20).id);
    let state = s.app.state().unwrap();
    let is = |l: &&Link| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b == [h.clone()];
    let links = vec![state.all::<Link>().find(is).unwrap().id.clone()];
    s.run(Command::LinksSet { links, status: Some(LinkStatus::Held), a: None, b: None, reach: None }).unwrap();
    let atom = s.atom(30.73).id;
    let shift = json!({ "cmd": "atoms.set", "args": { "atom": atom, "shift": 31.5 } });
    s.run(serde_json::from_value(shift).unwrap()).unwrap();
    s.run(Command::AtomsName { atom, label: "C-40".into() }).unwrap();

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
    assert!(new["shifts"].contains("31.50") && new["journal Acs"].contains("31.5"), "{}", new["shifts"]);
    assert!(told.values().all(|t| !t) && !in_the_window(&s).1, "{told:?}");
}
