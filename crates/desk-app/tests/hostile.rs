//! Projects from strangers: every free text says something that would do harm if a program took it for more than text.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{keep, session};
use desk_app::output::journal::Style;
use desk_app::output::{Export, content};
use desk_app::picture::PictureWish;
use desk_app::rpc::{Reply, handle};
use desk_core::model::SpectrumKind;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

/// Each contains `hurt`, by which it is recognised.
const PAYLOADS: &[&str] = &[
    "<img src=x onerror=\"window.hurt=1\">",
    "<script>window.hurt=2</script>",
    "</text><svg onload=\"window.hurt=3\"><a href=\"https://example.org/hurt\">",
    "\"><iframe src=\"https://example.org/hurt\"></iframe>",
    "[hurt](javascript:window.hurt=4) ![hurt](https://example.org/hurt.png)",
    "=HYPERLINK(\"https://example.org/hurt\",\"x\")",
    "@SUM(1)*cmd|'/c hurt'!A1",
    "hurt\r\n$$$$\r\nEXIT\r\n> <NMREDATA_ID>\r\nhurt",
    "]]><!--&hurt;%hurt; --><!DOCTYPE x SYSTEM \"https://example.org/hurt\">",
    "${window.hurt=5}{{constructor.constructor('window.hurt=6')()}}",
    "\u{202e}gpj.hurt\u{0}\u{7}\u{1b}]0;hurt\u{7}",
];

/// Where people, files and services put words of their own. The others are numbers, names of entities and fixed choices.
const FREE: &[&str] = &[
    "because",
    "by",
    "choices",
    "database",
    "de",
    "effort",
    "en",
    "engine_version",
    "ion",
    "kind_basis",
    "label",
    "model",
    "name",
    "pattern",
    "predictor",
    "provider",
    "pulse_sequence",
    "reason",
    "recipient",
    "reference_basis",
    "remarks",
    "solvent",
    "strategy",
    "text",
    "title",
    "why",
    "with",
];

/// Replaces every free text of a project by a payload; returns how many there were.
fn spoil(project: &Path) -> usize {
    fn walk(value: &mut Value, key: &str, count: &mut usize) {
        match value {
            Value::Object(map) => map.iter_mut().for_each(|(k, v)| walk(v, k, count)),
            Value::Array(list) => list.iter_mut().for_each(|v| walk(v, key, count)),
            Value::String(text) if FREE.contains(&key) => {
                *text = PAYLOADS[*count % PAYLOADS.len()].to_owned();
                *count += 1;
            }
            _ => {}
        }
    }
    let db = rusqlite::Connection::open(project).unwrap();
    let rows = |sql: &str| -> Vec<(i64, String)> {
        let mut statement = db.prepare(sql).unwrap();
        statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    // What an entity is after one step it has to be before the next: the same text gives the same payload.
    let mut known = std::collections::HashMap::new();
    let mut count = 0;
    for (step, entry) in rows("SELECT step, entry FROM journal ORDER BY step") {
        let mut entry: Value = serde_json::from_str(&entry).unwrap();
        for change in entry["changes"].as_array_mut().unwrap() {
            for side in ["before", "after"] {
                let was = change[side].to_string();
                let is = known.entry(was).or_insert_with(|| {
                    let mut value = change[side].clone();
                    walk(&mut value, "", &mut count);
                    value
                });
                change[side] = is.clone();
            }
        }
        for part in ["command", "why", "text", "actor"] {
            walk(&mut entry[part], part, &mut count);
        }
        let json = entry.to_string();
        let sum: String = Sha256::digest(&json).iter().map(|b| format!("{b:02x}")).collect();
        db.execute("UPDATE journal SET entry = ?1, sha256 = ?2 WHERE step = ?3", (json, sum, step)).unwrap();
    }
    for (line, text) in rows("SELECT line, json FROM transcript") {
        let mut said: Value = serde_json::from_str(&text).unwrap();
        walk(&mut said, "", &mut count);
        db.execute("UPDATE transcript SET json = ?1 WHERE line = ?2", (said.to_string(), line)).unwrap();
    }
    count
}

/// Names of all elements and attributes, from a reader that takes nothing that is not sound XML.
fn names(xml: &str) -> BTreeSet<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut names = BTreeSet::new();
    let mut open = 0;
    loop {
        use quick_xml::events::Event;
        match reader.read_event().unwrap() {
            Event::Start(e) => {
                open += 1;
                names.insert(e.name().as_ref().to_owned());
                names.extend(e.attributes().map(|a| format!("@{}", a.unwrap().key.as_ref())));
            }
            Event::Empty(e) => {
                names.insert(e.name().as_ref().to_owned());
                names.extend(e.attributes().map(|a| format!("@{}", a.unwrap().key.as_ref())));
            }
            Event::End(_) => open -= 1,
            Event::DocType(_) | Event::CData(_) | Event::PI(_) => panic!("not written by this app"),
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(open, 0);
    names
}

/// Writes the project the test of the finished app opens (`e2e/flows/04-hostile.mjs`).
#[test]
#[ignore = "writes tests/data/hostile.ailsadesk"]
fn write_the_hostile_project() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let to = here.join("tests/data/hostile.ailsadesk");
    std::fs::copy(here.join("../desk-core/tests/data/format-2.ailsadesk"), &to).unwrap();
    assert!(spoil(&to) > 100);
    rusqlite::Connection::open(&to).unwrap().execute_batch("VACUUM").unwrap();
}

#[test]
fn every_answer_to_a_hostile_project_is_an_answer() {
    let s = session();
    let file = s.folder.path().join("hostile.ailsadesk");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/hostile.ailsadesk"), &file).unwrap();
    s.app.open_project(&file).unwrap();
    assert_eq!(s.app.mended(), None, "it is hostile, not damaged");
    let ask = |method: &str, params: Value| match handle(&s.app, method, params) {
        Ok(Reply::Json(value)) => value.to_string(),
        Ok(Reply::Data(head, _)) => head.to_string(),
        Err(refusal) => refusal.to_string(),
    };
    assert!(ask("snapshot", Value::Null).matches("hurt").count() > 50, "the texts are there");
    for (method, params) in [
        ("journal", json!({})),
        ("report", Value::Null),
        ("journal_text", json!({ "style": "acs", "positions": true })),
        ("hints", Value::Null),
        ("checks", json!({})),
        ("conditions", Value::Null),
        ("conditions.list", Value::Null),
        ("engine.input", json!({})),
        ("engine.record", json!({ "run": "r1" })),
        ("import.report", json!({ "source": "src1" })),
        ("diagnostics.report", json!({ "window": {} })),
        ("lookup.suggest", Value::Null),
        ("spectrum.data", json!({ "spectrum": "s1" })),
    ] {
        ask(method, params);
    }
    // The report for the developers says nothing about the case.
    let report = ask("diagnostics.report", json!({ "window": {} }));
    assert!(!report.contains("hurt"), "{report}");
}

#[test]
fn what_leaves_the_app_holds_text_and_nothing_else() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through();
    let run = s.solve();
    s.conclude(&run);
    let input = |s: &common::Session| match handle(&s.app, "engine.input", json!({})).unwrap() {
        Reply::Json(value) => value.to_string(),
        Reply::Data(..) => panic!(),
    };
    let file = s.folder.path().join("case.ailsadesk");
    s.app.save_as(&file).unwrap();
    let get = |s: &common::Session, export: Export, ending: &str| content(&s.app, &export, ending).unwrap();
    let text = |s: &common::Session, export: Export, ending: &str| String::from_utf8(get(s, export, ending)).unwrap();
    let journal = || Export::Journal { style: Style::Acs, positions: true };
    let picture = |s: &common::Session, kind| {
        let wish = PictureWish {
            spectrum: s.spectrum(kind).id,
            marks: true,
            title: true,
            legend: true,
            ..PictureWish::default()
        };
        Export::Picture { wish: Box::new(wish) }
    };
    let sound = (
        names(&text(&s, picture(&s, SpectrumKind::Hmbc), "svg")),
        names(&text(&s, Export::Structure { key: None }, "svg")),
        text(&s, Export::Structures { key: None }, "sdf").matches("$$$$").count(),
        text(&s, Export::Structures { key: None }, "smi").lines().count(),
        text(&s, Export::Shifts, "csv").lines().count(),
        input(&s),
    );
    s.app.finish();
    assert!(spoil(&file) > 300);

    let t = session();
    t.app.open_project(&file).unwrap();
    assert_eq!(t.app.mended(), None);
    let svg = text(&t, picture(&t, SpectrumKind::Hmbc), "svg");
    keep("hostile-hmbc.svg", svg.as_bytes());
    assert!(names(&svg).is_subset(&sound.0), "{:?}", names(&svg).difference(&sound.0));
    let svg = text(&t, Export::Structure { key: None }, "svg");
    assert!(names(&svg).is_subset(&sound.1), "{:?}", names(&svg).difference(&sound.1));
    let html = text(&t, journal(), "html");
    keep("hostile.html", html.as_bytes());
    let body = html.split_once("</title>").unwrap().1.replace("</html>", "");
    let allowed = ["all", "b", "i", "p", "sub", "sup", "table", "tbody", "td", "th", "thead", "tr"];
    assert!(names(&format!("<all>{body}</all>")).iter().all(|n| allowed.contains(&n.as_str())), "{html}");
    let mut word = zip::ZipArchive::new(std::io::Cursor::new(get(&t, journal(), "docx"))).unwrap();
    let mut document = String::new();
    word.by_name("word/document.xml").unwrap().read_to_string(&mut document).unwrap();
    let usual = |n: &String| n.trim_start_matches('@').starts_with("w:") || n == "@xmlns:w" || n == "@xml:space";
    assert!(names(&document).iter().all(usual), "{:?}", names(&document));
    assert_eq!(text(&t, Export::Structures { key: None }, "sdf").matches("$$$$").count(), sound.2);
    assert_eq!(text(&t, Export::Structures { key: None }, "smi").lines().count(), sound.3);
    let csv = text(&t, Export::Shifts, "csv");
    keep("hostile.csv", csv.as_bytes());
    let formula = |cell: &str| cell.trim_start_matches('"').starts_with(['=', '@', '+']);
    assert!(csv.contains("hurt") && !csv.split([',', '\n']).any(formula), "{csv}");

    // What the engine is told does not depend on what things are called.
    let told = |input: &str| -> Vec<String> {
        let input: Value = serde_json::from_str(input).unwrap();
        let mut lines = Vec::new();
        fn texts(v: &Value, lines: &mut Vec<String>) {
            match v {
                Value::Object(m) => m.iter().for_each(|(k, v)| match v {
                    Value::String(s) if k == "text" => {
                        lines.extend(s.lines().map(|l| l.split(';').next().unwrap_or("").trim().to_owned()))
                    }
                    _ => texts(v, lines),
                }),
                Value::Array(l) => l.iter().for_each(|v| texts(v, lines)),
                _ => {}
            }
        }
        texts(&input["lines"], &mut lines);
        texts(&json!({ "text": input["text"] }), &mut lines);
        lines.retain(|l| !l.is_empty());
        lines
    };
    assert!(told(&sound.5).len() > 20, "{}", sound.5);
    assert_eq!(told(&input(&t)), told(&sound.5));
}
