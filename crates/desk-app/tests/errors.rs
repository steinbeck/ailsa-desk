//! What the system refuses, made to happen: every method that reads or writes a file a person has named, and the app's own
//! folders. The answer has to be said in both languages, without a word of the system.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, session};
use desk_core::text::Text;
use serde_json::{Value, json};
use std::path::Path;

/// Words that stand in no German sentence of the app.
const ENGLISH: &[&str] =
    &["the", "is", "are", "of", "not", "no", "file", "error", "denied", "cannot", "such", "directory", "invalid"];

fn refused(s: &Session, method: &str, params: &Value) -> Text {
    match desk_app::rpc::handle(&s.app, method, params.clone()) {
        Err(refusal) => refusal.text,
        Ok(_) => panic!("{method} {params} was carried out"),
    }
}

fn is_said_in_both(text: &Text, of: &str) {
    assert!(text.en != text.de, "{of}: {text:?}");
    assert!(!format!("{} {}", text.en, text.de).contains("os error"), "{of}: {text:?}");
    // Names stand in quotation marks and belong to the person.
    let german = text.de.split(['„', '“']).step_by(2).collect::<String>().to_lowercase();
    for word in german.split(|c: char| !c.is_alphanumeric()) {
        assert!(!ENGLISH.contains(&word), "{of}: “{word}” in: {}", text.de);
    }
}

fn data(path: &Path) -> Value {
    json!({ "command": { "cmd": "data.import", "args": { "paths": [path] } }, "why": null })
}

#[test]
fn what_the_system_refuses_is_said_in_both_languages() {
    let s = session();
    s.work_through();
    let gone = s.folder.path().join("not there");
    let folder = s.folder.path().join("a folder");
    std::fs::create_dir(&folder).unwrap();
    let empty = s.folder.path().join("empty.dx");
    std::fs::write(&empty, "").unwrap();
    let nonsense = s.folder.path().join("nonsense.db");
    std::fs::write(&nonsense, "no database at all, but long enough to be looked at".repeat(40)).unwrap();
    let cases = [
        ("lookup.use_file", json!({ "path": nonsense })),
        ("export", json!({ "export": { "what": "shifts" }, "path": gone.join("x.csv") })),
        ("export", json!({ "export": { "what": "shifts" }, "path": folder })),
        ("lsd.save", json!({ "path": gone.join("x.lsd"), "text": "MULT 1 C 3 3", "combination": 0 })),
        ("lsd.save", json!({ "path": folder, "text": "MULT 1 C 3 3", "combination": 0 })),
        ("project.save_clean", json!({ "path": gone.join("x.ailsadesk") })),
        ("project.save_as", json!({ "path": gone.join("x.ailsadesk") })),
        ("project.save_copy", json!({ "path": gone.join("x.ailsadesk") })),
        ("project.open", json!({ "path": gone.join("x.ailsadesk") })),
        ("project.open", json!({ "path": folder })),
        ("project.open", json!({ "path": empty })),
        ("lookup.use_file", json!({ "path": gone.join("x.db") })),
        ("lookup.use_file", json!({ "path": empty })),
        ("run", data(&gone)),
        ("run", data(&empty)),
        ("settings.set", json!({ "settings": { "wheel": 3 } })),
    ];
    for (method, params) in &cases {
        is_said_in_both(&refused(&s, method, params), &format!("{method} {params}"));
    }
}

#[test]
fn the_reason_is_the_right_one() {
    let s = session();
    s.work_through();
    let gone = s.folder.path().join("not there");
    let folder = s.folder.path().join("a folder.csv");
    std::fs::create_dir(&folder).unwrap();
    let shifts = |path: &Path| json!({ "export": { "what": "shifts" }, "path": path });
    for (method, params, reason) in [
        ("export", shifts(&gone.join("x.csv")), "den Ordner gibt es nicht mehr"),
        ("export", shifts(&folder), "dort liegt schon ein Ordner dieses Namens"),
        ("project.open", json!({ "path": gone }), "diese Datei gibt es nicht"),
        ("project.open", json!({ "path": folder }), "das ist ein Ordner"),
    ] {
        let said = refused(&s, method, &params).de;
        assert!(said.contains(reason), "{method}: {said}");
    }
}

/// A project cut off while it was copied, wherever the cut is: it is refused or mended, and both is said in both languages.
#[test]
fn a_project_cut_off_is_explained_in_both_languages() {
    let s = session();
    s.work_through();
    let whole = s.folder.path().join("whole.ailsadesk");
    s.app.save_as(&whole).unwrap();
    let bytes = std::fs::read(&whole).unwrap();
    let mut refused = 0;
    // Nine cuts somewhere, and three so early that hardly more than the first page is there.
    let places = (1..10).map(|tenth| bytes.len() * tenth / 10).chain([2048, 4096, 8192]);
    for place in places {
        let cut = s.folder.path().join(format!("cut {place}.ailsadesk"));
        std::fs::write(&cut, bytes.get(..place).unwrap()).unwrap();
        match desk_app::rpc::handle(&s.app, "project.open", json!({ "path": cut })) {
            Err(refusal) => {
                refused += 1;
                is_said_in_both(&refusal.text, &format!("cut at {place}"));
            }
            Ok(_) => {
                let snapshot = desk_app::rpc::handle(&s.app, "snapshot", json!({}));
                let Ok(desk_app::rpc::Reply::Json(snapshot)) = snapshot else { panic!("no snapshot") };
                let said: Text = serde_json::from_value(snapshot["damage"].clone()).unwrap();
                is_said_in_both(&said, &format!("mended, cut at {place}"));
            }
        }
    }
    assert!(refused > 0, "each cut was mended, and no refusal was looked at");
}

/// The app's own folders can be full or taken away as well.
#[test]
fn trouble_with_its_own_folders_is_said_in_both_languages() {
    let s = session();
    s.work_through();
    // A file where a folder is to be made: the same on every system, and nobody has to have fewer rights than usual.
    let _ = std::fs::remove_dir_all(&s.app.places.scratch);
    std::fs::write(&s.app.places.scratch, "in the way").unwrap();
    if s.app.places.lsd.is_some() {
        is_said_in_both(&refused(&s, "blame", &json!({})), "blame");
    }
}
