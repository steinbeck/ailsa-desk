//! Conditions beside the correlations: what they carry, other engines, and an LSD input written by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_app::checks::CheckKind;
use desk_app::conditions::{Conditions, Effect, EngineInput, InputByHand};
use desk_app::engines::{EngineInfo, Isomers};
use desk_app::rpc::{Reply, handle};
use desk_app::search::{CANDIDATES, LiveState, StoredCandidates};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, AtomSet, Count, EngineRun, Hybrid, Id, LinkKind, LinkStatus, RunState, SearchOutcome};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Shift, hydrogens and hybridisation of the carbons of the example (nmrXiv S3041, C14H18O2).
const CARBONS: [(f64, u8, Hybrid); 14] = [
    (199.95, 0, Hybrid::Sp2),
    (163.11, 0, Hybrid::Sp2),
    (142.80, 1, Hybrid::Sp2),
    (117.32, 0, Hybrid::Sp2),
    (107.20, 1, Hybrid::Sp2),
    (57.93, 0, Hybrid::Sp3),
    (47.54, 0, Hybrid::Sp3),
    (38.13, 1, Hybrid::Sp3),
    (30.73, 2, Hybrid::Sp3),
    (29.43, 2, Hybrid::Sp3),
    (28.54, 2, Hybrid::Sp3),
    (19.70, 3, Hybrid::Sp3),
    (17.83, 3, Hybrid::Sp3),
    (14.57, 3, Hybrid::Sp3),
];

/// The program is there, or the test says that it was skipped.
fn has(program: &str) -> bool {
    let there = std::env::var_os(program).is_some_and(|p| std::path::Path::new(&p).is_file());
    if !there {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "{program} does not name a program");
        eprintln!("skipped: {program} is not set");
    }
    there
}

fn one(s: &Session, command: Command) -> Id {
    s.run(command).unwrap().first().cloned().unwrap()
}

fn atom(s: &Session, element: &str, shift: Option<f64>, hydrogens: Vec<u8>, hybrid: Vec<Hybrid>) -> Id {
    let element = element.into();
    one(s, Command::AtomsAdd { element, shift, hydrogens, hybrid, proton_shifts: vec![], peak: None })
}

fn formula(s: &Session, formula: &str) {
    let formula = Some(formula.into());
    s.run(Command::SampleSet { formula, charge: None, solvent: None, exact_mass: None }).unwrap();
}

/// The second round of the evaluation by hand: 45 structures, 10 with the C=O. Returns the atoms and the bond.
fn worked() -> (Session, Vec<Id>, Id) {
    let s = session();
    formula(&s, "C14H18O2");
    let mut atoms: Vec<Id> = CARBONS.iter().map(|(x, h, y)| atom(&s, "C", Some(*x), vec![*h], vec![*y])).collect();
    atoms.push(atom(&s, "O", None, vec![0], vec![Hybrid::Sp2]));
    atoms.push(atom(&s, "O", None, vec![0], vec![Hybrid::Sp3]));
    let link = |kind, a: usize, b: usize| {
        let (a, b) = (vec![atoms[a - 1].clone()], vec![atoms[b - 1].clone()]);
        s.run(Command::LinksAdd { kind, a, b, status: LinkStatus::Used, reach: None }).unwrap();
    };
    for (a, b) in [(3, 5), (9, 11), (11, 8), (8, 14)] {
        link(LinkKind::Cosy, a, b);
    }
    for (a, b) in [(1, 12), (6, 12), (7, 12), (9, 12), (6, 13), (7, 13), (8, 13), (10, 13), (7, 14), (8, 14), (11, 14)]
    {
        link(LinkKind::Hmbc, a, b);
    }
    let bond = one(&s, Command::BondsAdd { a: atoms[0].clone(), b: atoms[14].clone() });
    (s, atoms, bond)
}

fn ask<T: DeserializeOwned>(s: &Session, method: &str, params: Value) -> Result<T, Refusal> {
    match handle(&s.app, method, params)? {
        Reply::Json(value) => Ok(serde_json::from_value(value).unwrap()),
        Reply::Data(..) => panic!("no data expected"),
    }
}

fn settings(change: Value) -> Command {
    let mut all = json!({
        "engine": null, "time_limit_s": null, "max_solutions": null, "long_range": null, "forbidden_rings": null,
        "bredt": null, "max_combinations": null, "extra_lsd": null,
    });
    all.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
    serde_json::from_value(json!({ "cmd": "search.set", "args": all })).unwrap()
}

fn search(s: &Session) -> (EngineRun, StoredCandidates) {
    let run = one(s, Command::SearchStart { long_range: None });
    let end = Instant::now() + Duration::from_secs(40);
    while Instant::now() < end {
        let state = s.app.state().unwrap();
        let entity = state.get::<EngineRun>(&run).unwrap();
        if entity.state == RunState::Done {
            let bytes = s.app.with_desk(|d| Ok(d.store().artefact(run.as_str(), CANDIDATES)?)).unwrap().unwrap();
            return (entity.clone(), serde_json::from_slice(&bytes).unwrap());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the search does not end");
}

fn effect(structures: u32) -> Effect {
    Effect { structures, complete: true, outcome: SearchOutcome::Solutions }
}

#[test]
fn each_condition_says_what_it_carries() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let (s, atoms, bond) = worked();
    // The CH at 38.13 carries the methyl group at 14.57 in every one of the ten structures.
    let of = AtomSet::CarbonWithHydrogens { count: 3 };
    let rule = one(&s, Command::RulesAdd { atoms: vec![atoms[7].clone()], count: Count::Exactly, n: 1, of });
    let found: Conditions = ask(&s, "conditions", json!({})).unwrap();
    let item = |id: &str| found.items.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} in {found:?}"));
    assert_eq!(found.now, effect(10));
    assert_eq!(item(bond.as_str()).without, effect(45));
    assert_eq!(item(rule.as_str()).without, effect(10));
    assert_eq!(item(rule.as_str()).text.de, "C8 hat genau einen CH3-Nachbarn");
    assert_eq!(item("bredt").text.en, "no double bonds at bridgeheads");
    // Correlations have a place of their own.
    assert!(!found.items.iter().any(|c| c.id.starts_with('l')));
}

#[test]
fn a_condition_can_be_tried_without_being_entered() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let (s, _, bond) = worked();
    let steps = s.app.with_desk(|d| Ok(d.journal().last_step())).unwrap();
    let attempt = |command: Command| ask::<Effect>(&s, "conditions.try", json!({ "command": command }));
    assert_eq!(attempt(Command::BondsRemove { bonds: vec![bond] }).unwrap(), effect(45));
    let narrower = attempt(settings(json!({ "forbidden_rings": [3, 4] }))).unwrap();
    assert!(narrower.structures > 0 && narrower.structures < 10, "{narrower:?}");
    // What is refused as a command is refused here as well, and nothing is left behind.
    assert!(attempt(settings(json!({ "forbidden_rings": [2] }))).is_err());
    assert_eq!(s.app.with_desk(|d| Ok(d.journal().last_step())).unwrap(), steps);
}

#[test]
fn the_input_names_the_origin_of_its_lines() {
    let (s, atoms, bond) = worked();
    s.run(settings(json!({ "forbidden_rings": [3], "long_range": 1, "extra_lsd": "; mine" }))).unwrap();
    let input: EngineInput = ask(&s, "engine.input", json!({})).unwrap();
    let from = |start: &str| input.lines.iter().find(|l| l.text.starts_with(start)).unwrap();
    let what = |start: &str| from(start).what.clone().unwrap().de;
    assert_eq!((from("MULT 4 ").from.as_ref(), what("MULT 4 ").as_str()), (Some(&atoms[3]), "C4 (117.32)"));
    assert_eq!((from("BOND").from.as_ref(), what("BOND").as_str()), (Some(&bond), "Bindung C1–O1"));
    assert!(what("HMBC 1 12").starts_with("HMBC H-C12 – C1"), "{}", what("HMBC 1 12"));
    assert_eq!(what("DEFF F1"), "keine 3-Ringe");
    assert_eq!(what("ELIM"), "Korrelationen, die weiter reichen dürfen");
    assert_eq!(what("; mine"), "von Hand ergänzt");
    // A COSY correlation is handed over in a weaker form; the input says so.
    assert!(input.lines.iter().any(|l| l.text.starts_with("; l") && l.text.contains("checked afterwards")));
    assert!(input.files.contains_key("ring3") && input.by_hand.is_none() && input.problem.is_none());
}

#[test]
fn a_text_by_hand_stands_apart() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let (s, atoms, _) = worked();
    s.run(settings(json!({ "forbidden_rings": [3] }))).unwrap();
    let (usual, _) = search(&s);
    let input: EngineInput = ask(&s, "engine.input", json!({})).unwrap();
    let text: String = input.lines.iter().map(|l| format!("{}\n", l.text)).collect();
    s.app.live.switch(&s.app, true);

    // Taken over as it stands, it gives the same; the file it names for the ring comes along.
    s.run(Command::SearchSetManualLsd { text: text.clone() }).unwrap();
    assert_eq!(s.app.live.state().unwrap().state, LiveState::ByHand);
    let (run, stored) = search(&s);
    assert_eq!((run.manual_input, run.outcome, run.structures), (true, usual.outcome, usual.structures));
    assert_eq!((run.engine.as_str(), &stored.atoms, stored.by_hand), ("lsd", &atoms, true));
    assert_ne!(run.problem, usual.problem);

    // Without the bond more structures fit. The entries still have it; nothing is checked against them.
    let wider: String = text.lines().filter(|l| !l.starts_with("BOND")).map(|l| format!("{l}\n")).collect();
    s.run(Command::SearchSetManualLsd { text: wider }).unwrap();
    let (run, _) = search(&s);
    assert!(run.structures > usual.structures && run.removed.is_empty());

    // Changing an entry does not make the result out of date, because it does not rest on the entries.
    s.run(settings(json!({ "bredt": false }))).unwrap();
    assert_eq!(s.app.live.state().unwrap().problem, run.problem);

    // An AI cannot know what the text says.
    let ai = Actor::Ai { run: "ai1".into(), model: "m".into() };
    s.app
        .with_desk(|d| {
            let step = d.journal().last_step();
            d.guard().saw("ai1", step);
            Ok(())
        })
        .unwrap();
    let refused = s.app.run(&ai, Command::SearchStart { long_range: None }, Some("try".into())).unwrap_err();
    assert_eq!(refused.code, "not_allowed");

    // One step leads back.
    s.run(Command::SearchSetManualLsd { text: String::new() }).unwrap();
    assert_ne!(s.app.live.state().unwrap().state, LiveState::ByHand);
    s.app.live.switch(&s.app, false);
}

#[test]
fn a_text_that_cannot_work_is_refused_before_the_start() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let (s, _, _) = worked();
    let runs = || s.app.state().unwrap().all::<EngineRun>().count();
    let two = "MULT 1 C 3 3\nMULT 2 C 3 3\n";
    let precious = s.folder.path().join("precious.txt");
    std::fs::write(&precious, "precious").unwrap();
    let couf = format!("{two}COUF \"{}\"\n", precious.to_string_lossy().replace('\\', "/"));
    for text in ["LIST L1 1\n", "MULT 2 C 3 3\n", couf.as_str()] {
        s.run(Command::SearchSetManualLsd { text: text.into() }).unwrap();
        assert!(s.run(Command::SearchStart { long_range: None }).is_err(), "{text}");
        let seen: InputByHand = ask(&s, "lsd.check", json!({ "text": text })).unwrap();
        assert!(seen.problem.is_some(), "{text}");
    }
    assert_eq!((runs(), std::fs::read_to_string(&precious).unwrap().as_str()), (0, "precious"));

    // Reading elsewhere is allowed and said. Atoms the project does not know get no name of the project.
    let text = format!("{two}DEFF F1 \"/elsewhere/ring\"\n");
    let seen: InputByHand = ask(&s, "lsd.check", json!({ "text": text })).unwrap();
    assert_eq!((seen.problem, seen.outside.len(), seen.outside[0].path.as_str()), (None, 1, "/elsewhere/ring"));
    s.run(Command::SearchSetManualLsd { text: "MULT 1 O 3 1\nMULT 2 C 3 3\n".into() }).unwrap();
    let (run, stored) = search(&s);
    assert_eq!((run.structures, stored.atoms[0].as_str(), stored.atoms[1].as_str().starts_with('a')), (1, "#1", true));
}

#[test]
fn surge_searches_and_says_what_it_leaves_aside() {
    if !has("AILSA_DESK_SURGE") {
        return;
    }
    let s = session();
    formula(&s, "C5H8O");
    let open = |shift| atom(&s, "C", shift, vec![0, 1, 2, 3], vec![Hybrid::Sp2, Hybrid::Sp3]);
    let atoms: Vec<Id> = [Some(210.0), Some(40.0), None, None, None].into_iter().map(open).collect();
    atom(&s, "O", None, vec![0, 1], vec![Hybrid::Sp2, Hybrid::Sp3]);
    let (a, b) = (vec![atoms[0].clone()], vec![atoms[1].clone()]);
    s.run(Command::LinksAdd { kind: LinkKind::Hmbc, a, b, status: LinkStatus::Used, reach: None }).unwrap();
    s.run(settings(json!({ "engine": "surge" }))).unwrap();

    let engines: Vec<EngineInfo> = ask(&s, "engines", json!({})).unwrap();
    let surge = engines.iter().find(|e| e.key == "surge").unwrap();
    assert!(surge.installed && surge.uses == ["forbidden_rings"] && surge.refuses.is_none());
    let links = surge.unused.iter().find(|u| u.part == "links").unwrap();
    assert_eq!((links.entries, links.checked), (1, false));
    assert!(engines[0].unused.is_empty());

    let (run, stored) = search(&s);
    assert_eq!(
        (run.engine.as_str(), run.engine_version.as_str(), run.outcome),
        ("surge", "2.0", SearchOutcome::Solutions)
    );
    assert!(run.unused.contains(links) && !stored.follows_entries() && run.structures > 20);
    let list: Vec<desk_app::checks::Check> = ask(&s, "checks", json!({ "run": run.id })).unwrap();
    let first = &list[0];
    assert!(first.kind == CheckKind::EntriesNotUsed && first.text.en.contains("aside: 1 correlation."), "{first:?}");

    // The number for the formula alone is the published one (doi:10.1186/s13321-022-00604-9 and the manual of Surge).
    formula(&s, "C10H16O");
    let isomers: Isomers = ask(&s, "isomers", json!({})).unwrap();
    assert_eq!((isomers.count, isomers.problem), (Some(452_458), None));
}

#[test]
fn a_saved_input_brings_its_files_and_replaces_nothing() {
    let (s, _, _) = worked();
    s.run(settings(json!({ "forbidden_rings": [3] }))).unwrap();
    let folder = s.folder.path().join("Für LSD");
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("eingabe.lsd");
    let save = |text: &str| ask::<Value>(&s, "lsd.save", json!({ "path": path, "text": text }));
    save("one").unwrap();
    save("two").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
    assert!(std::fs::read_to_string(folder.join("ring3")).unwrap().contains("LINK S3 S1"));
    std::fs::write(folder.join("ring3"), "mine").unwrap();
    assert!(save("three").is_err());
    assert_eq!(std::fs::read_to_string(folder.join("ring3")).unwrap(), "mine");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
}
