//! Conditions beside the correlations: what they carry, other engines, and an LSD input written by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_app::checks::CheckKind;
use desk_app::conditions::{Conditions, Effect, EngineInput, InputByHand};
use desk_app::engines::{EngineInfo, Isomers};
use desk_app::fragments::{Block, Sketch};
use desk_app::rpc::{Reply, handle};
use desk_app::search::{CANDIDATES, LiveState, StoredCandidates};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{
    Actor, AtomSet, Count, EngineRun, FragmentUse, Hybrid, Id, LinkKind, LinkStatus, RunState, SearchOutcome,
};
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

/// SMILES of every candidate of a run, written by RDKit.
fn smiles(s: &Session, run: &EngineRun) -> Vec<String> {
    let list: Value = ask(s, "candidates", json!({ "run": run.id, "most": 200 })).unwrap();
    list["items"].as_array().unwrap().iter().map(|c| c["smiles"].as_str().unwrap().to_owned()).collect()
}

/// How many of the structures contain a pattern, according to RDKit.
fn with_pattern(s: &Session, smarts: &str, list: &[String]) -> usize {
    let mols: Vec<Value> = list.iter().map(|s| json!({ "smiles": s })).collect();
    let answer =
        s.app.chem.call("mol.substructure", json!({ "smarts": smarts, "mols": mols }), Duration::from_secs(30));
    answer.unwrap()["matches"].as_array().unwrap().iter().filter(|m| !m.as_array().unwrap().is_empty()).count()
}

/// With a fragment required and forbidden the structures fall into two halves, and RDKit agrees on which is which.
#[test]
fn required_and_forbidden_fragments_are_obeyed() {
    if !has("AILSA_DESK_LSD") || std::env::var_os("AILSA_DESK_CHEM_RUNTIME").is_none() {
        return;
    }
    let (s, _, bond) = worked();
    s.run(Command::BondsRemove { bonds: vec![bond] }).unwrap();
    let (whole, _) = search(&s);
    assert_eq!(whole.structures, 45);
    // RDKit writes four of them in two ways: double bonds in different places of a ring that it does not call aromatic.
    let all = smiles(&s, &whole);
    // Pattern as typed, the same for RDKit. An aromatic ring, bond orders, stated hydrogens, a ring of any atoms.
    for (typed, smarts) in [
        ("c1ccoc1", "c1ccoc1"),
        ("CC(=O)C", "[#6]-,:[#6](=O)-,:[#6]"),
        ("[CH3]CO", "[CH3]-[#6]-,:[#8]"),
        ("*1~*~*1", "*1~*~*1"),
        ("O=C1C~C~CO1", "O=[#6]1-,:[#6]~[#6]~[#6]-,:O1"),
        // A saturated ring is no aromatic one, although each bond of an aromatic ring may be a single one.
        ("C1CCCCC1", "[#6]1-[#6]-[#6]-[#6]-[#6]-[#6]-1"),
        ("C1CCCC1", "[#6]1-[#6]-[#6]-[#6]-[#6]-1"),
    ] {
        let drawn: Sketch = ask(&s, "fragments.read", json!({ "text": typed })).unwrap();
        let known = with_pattern(&s, smarts, &all);
        let (name, mode) = (typed.to_owned(), FragmentUse::Required);
        let fragment = one(&s, Command::FragmentsAdd { name, mode, atoms: drawn.atoms, bonds: drawn.bonds });
        let (half, _) = search(&s);
        let required = smiles(&s, &half);
        assert_eq!((required.len(), with_pattern(&s, smarts, &required)), (known, known), "{typed}");
        let turn = |mode| Command::FragmentsSet {
            fragment: fragment.clone(),
            name: None,
            mode: Some(mode),
            atoms: None,
            bonds: None,
        };
        s.run(turn(FragmentUse::Forbidden)).unwrap();
        let (rest, _) = search(&s);
        let forbidden = smiles(&s, &rest);
        assert_eq!((forbidden.len(), with_pattern(&s, smarts, &forbidden)), (all.len() - known, 0), "{typed}");
        assert_eq!(half.structures + rest.structures, 45, "{typed}");
        s.run(turn(FragmentUse::Off)).unwrap();
        assert_eq!(search(&s).0.structures, 45, "{typed}");
        s.run(Command::FragmentsRemove { fragments: vec![fragment] }).unwrap();
        eprintln!("{typed}: {} of 45", half.structures);
    }
}

#[test]
fn an_atom_of_a_fragment_can_be_a_signal() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let (s, atoms, bond) = worked();
    s.run(Command::BondsRemove { bonds: vec![bond] }).unwrap();
    // "199.95 ppm is a C=O", said as a fragment instead of a bond: the same ten structures.
    let mut drawn: Sketch = ask(&s, "fragments.block", json!({ "key": "carbonyl" })).unwrap();
    drawn.atoms[0].is = Some(atoms[0].clone());
    let (name, mode) = ("C=O".into(), FragmentUse::Required);
    let add = Command::FragmentsAdd { name, mode, atoms: drawn.atoms.clone(), bonds: drawn.bonds.clone() };
    s.run(add).unwrap();
    assert_eq!(search(&s).0.structures, 10);
    // One signal is one atom.
    drawn.atoms[1] = drawn.atoms[0].clone();
    let (name, mode) = ("twice".into(), FragmentUse::Forbidden);
    let refused = s.run(Command::FragmentsAdd { name, mode, atoms: drawn.atoms, bonds: drawn.bonds }).unwrap_err();
    assert_eq!(refused.text.de, "C1 kann nicht zwei Atome des Fragments sein.");
    let told = desk_app::ai::describe::atoms(&s.app.state().unwrap());
    assert!(told.contains(&format!("  1 C is {} (C1), 2 O; 1=2\n", atoms[0])), "{told}");
}

#[test]
fn a_fragment_keeps_its_reason_while_it_is_switched_off() {
    let s = session();
    let drawn: Sketch = ask(&s, "fragments.block", json!({ "key": "ester" })).unwrap();
    let (name, mode) = ("Ester".into(), FragmentUse::Required);
    let add = Command::FragmentsAdd { name, mode, atoms: drawn.atoms, bonds: drawn.bonds };
    let id = s.app.run(&Actor::Human, add, Some("IR 1735".into())).unwrap().created.remove(0);
    let turn = |mode| {
        let (name, atoms, bonds) = (None, None, None);
        s.run(Command::FragmentsSet { fragment: id.clone(), name, mode: Some(mode), atoms, bonds }).unwrap();
        s.app.state().unwrap().get::<desk_core::model::Fragment>(&id).unwrap().basis.en.clone()
    };
    assert_eq!(turn(FragmentUse::Off), "IR 1735");
    assert_eq!(turn(FragmentUse::Required), "IR 1735");
    assert_eq!(turn(FragmentUse::Forbidden), "");
}

#[test]
fn an_atom_with_too_many_bonds_is_refused_and_can_be_drawn_all_the_same() {
    let s = session();
    for (typed, fine) in [("CC(C)(C)C", true), ("CC(C)(C)(C)C", false), ("CC(=C)(C)C", false), ("*S(*)(*)(*)*", false)]
    {
        let drawn: Sketch = ask(&s, "fragments.read", json!({ "text": typed })).unwrap();
        if std::env::var_os("AILSA_DESK_CHEM_RUNTIME").is_some() {
            // Neighbours lie at the distance of a bond, not around a circle.
            let place = |i: u32| (drawn.atoms[i as usize].x, drawn.atoms[i as usize].y);
            let length = |b: &desk_core::model::FragmentBond| {
                let (p, q) = (place(b.a), place(b.b));
                (p.0 - q.0).hypot(p.1 - q.1)
            };
            assert!(drawn.bonds.iter().all(|b| (1.2..1.8).contains(&length(b))), "{typed}: {:?}", drawn.atoms);
        }
        let (name, mode) = (typed.into(), FragmentUse::Required);
        let added = s.run(Command::FragmentsAdd { name, mode, atoms: drawn.atoms, bonds: drawn.bonds });
        assert_eq!(added.is_ok(), fine, "{typed}: {added:?}");
    }
}

#[test]
fn entries_that_exclude_each_other_are_named_in_the_doubts() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let (s, atoms, _) = worked();
    // 11 and 8 are neighbours by COSY; an HMBC correlation over exactly three bonds says that they are not.
    let (a, b) = (vec![atoms[7].clone()], vec![atoms[10].clone()]);
    let far = Command::LinksAdd { kind: LinkKind::Hmbc, a, b, status: LinkStatus::Used, reach: Some([3, 3]) };
    let far = one(&s, far);
    let (run, stored) = search(&s);
    assert_eq!((run.outcome, stored.clash.len()), (SearchOutcome::NoSolution, 2));
    let list: Vec<desk_app::checks::Check> = ask(&s, "checks", json!({ "run": run.id })).unwrap();
    let said = list.iter().find(|c| c.kind == CheckKind::NothingFits).unwrap();
    assert!(said.refs.len() == 2 && said.refs.contains(&far), "{said:?}");
    assert!(said.text.de.contains("COSY") && said.text.de.contains(" und HMBC H-C11"), "{}", said.text.de);
    // Without it they are fine again.
    s.run(Command::LinksRemove { links: vec![far] }).unwrap();
    assert_eq!(search(&s).0.structures, 10);
}

#[test]
fn reasons_are_given_in_the_words_of_a_chemist() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let set = |s: &Session, atom: &Id, args: Value| {
        let mut all = json!({ "atom": atom });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        s.run(serde_json::from_value(json!({ "cmd": "atoms.set", "args": all })).unwrap()).unwrap();
    };
    let doubts = |s: &Session, run: &EngineRun| -> Vec<String> {
        let list: Vec<desk_app::checks::Check> = ask(s, "checks", json!({ "run": run.id })).unwrap();
        list.into_iter()
            .filter(|c| matches!(c.kind, CheckKind::NothingFits | CheckKind::Incomplete))
            .map(|c| c.text.de)
            .collect()
    };
    // CH 5 and C 4 exchanged: the balance agrees, but two correlations need a proton on 5.
    let (s, atoms, _) = worked();
    set(&s, &atoms[4], json!({ "hydrogens": [0] }));
    set(&s, &atoms[3], json!({ "hydrogens": [1] }));
    let (run, _) = search(&s);
    assert_eq!(run.outcome, SearchOutcome::Refused);
    let said = doubts(&s, &run);
    let proton = "ist eine Korrelation eines Protons an C5, und dort ist keines.";
    assert!(said.iter().any(|t| t.starts_with("COSY") && t.ends_with(proton)), "{said:?}");
    // An odd number of sp2 atoms.
    let (s, atoms, _) = worked();
    set(&s, &atoms[5], json!({ "hybrid": ["sp2"] }));
    let said = doubts(&s, &search(&s).0);
    assert!(said.iter().any(|t| t.starts_with("Die Zahl der sp²-Atome ist ungerade: 7.")), "{said:?}");
}

#[test]
fn building_blocks_and_skeletons_are_at_hand() {
    let s = session();
    let blocks: Vec<Block> = ask(&s, "fragments.blocks", json!({})).unwrap();
    let ours = blocks.iter().filter(|b| !b.key.contains('/')).count();
    assert!(ours > 30 && blocks.iter().any(|b| b.key == "amide" && b.elements == ["N", "O"]));
    assert!(ask::<Sketch>(&s, "fragments.block", json!({ "key": "../../secret" })).is_err());
    assert!(ask::<Sketch>(&s, "fragments.block", json!({ "key": "MONOTERP/../../toc" })).is_err());
    let nitro: Sketch = ask(&s, "fragments.read", json!({ "text": "C[N+](=O)[O-]" })).unwrap();
    assert!(nitro.ignored.is_empty() && nitro.rewritten.is_some_and(|t| t.de.contains("ohne Ladungen")));
    let refused = ask::<Sketch>(&s, "fragments.read", json!({ "text": "C[R1]" })).unwrap_err();
    assert!(refused.text.de.contains("[R1]"), "{refused}");
    if !has("AILSA_DESK_LSD") {
        return;
    }
    // Every skeleton that comes with LSD can be read, and one of them is what its name says.
    let skeletons: Vec<&Block> = blocks.iter().filter(|b| b.key.contains('/')).collect();
    assert_eq!(skeletons.len(), 481);
    for block in &skeletons {
        let sketch = desk_app::fragments::block(&s.app, &block.key);
        assert!(sketch.is_ok_and(|s| s.atoms.len() > 5 && s.bonds.len() + 1 >= s.atoms.len()), "{block:?}");
    }
    let bornane = skeletons.iter().find(|b| b.name.en == "Bornane").unwrap();
    let bornane = desk_app::fragments::block(&s.app, &bornane.key).unwrap();
    assert_eq!((bornane.atoms.len(), bornane.bonds.len()), (10, 11));
}

/// All isomers of some formulas without rings of three and four and without the cages Bredt's rule excludes, sorted by our
/// own search for fragments and by RDKit. Two kinds are left out, because the difference is meant. RDKit lets a carbon with a C=C out of the ring take part
/// and calls 2,3-dimethylidene-2,3-dihydrofuran a furan; and it finds benzene in bicyclo[2.2.2]octatriene cages.
#[test]
fn aromatic_rings_are_those_of_rdkit() {
    if !has("AILSA_DESK_SURGE") || std::env::var_os("AILSA_DESK_CHEM_RUNTIME").is_none() {
        return;
    }
    let patterns =
        ["c1ccccc1", "c1ccoc1", "c1ccnc1", "c1ccncc1", "c1ccsc1", "C~c1ccccc1", "c1ccc2occc2c1", "O=c1cccc[nH]1"];
    let (mut hits, mut compared) = ([0; 8], 0);
    for (of, carbons, others) in [("C7H8O", 7, "O"), ("C5H5NO", 5, "NO"), ("C6H6S", 6, "S"), ("C8H6O", 8, "O")] {
        let s = session();
        formula(&s, of);
        let open = |element: &str| {
            let hybrid = vec![Hybrid::Sp, Hybrid::Sp2, Hybrid::Sp3];
            let most = if element == "C" { 3 } else { 1 + u8::from(element == "N") };
            atom(&s, element, None, (0..=most).collect(), hybrid);
        };
        (0..carbons).for_each(|_| open("C"));
        others.chars().for_each(|c| open(&c.to_string()));
        s.run(settings(
            json!({ "engine": "surge", "max_solutions": 60_000, "forbidden_rings": [3, 4], "bredt": true }),
        ))
        .unwrap();
        let (run, stored) = search(&s);
        assert_eq!(run.outcome, SearchOutcome::Solutions, "{of}");
        let all: Vec<_> = stored.candidates.iter().flat_map(|c| &c.assignments).collect();
        let mols: Vec<Value> = all
            .iter()
            .map(|s| {
                let atoms = s.nodes.iter().enumerate();
                let atoms = atoms.map(|(i, n)| json!({ "id": i, "element": n.element, "h": n.hydrogens }));
                let bonds = s.bonds.iter().map(|(a, b, o)| json!({ "a": a, "b": b, "order": o }));
                json!({ "atoms": atoms.collect::<Vec<_>>(), "bonds": bonds.collect::<Vec<_>>() })
            })
            .collect();
        let matched = |smarts: &str| -> Vec<bool> {
            let params = json!({ "smarts": smarts, "mols": mols, "max_matches": 1 });
            let answer = s.app.chem.call("mol.substructure", params, Duration::from_secs(50)).unwrap();
            answer["matches"].as_array().unwrap().iter().map(|m| !m.as_array().unwrap().is_empty()).collect()
        };
        let (outside, cage) = (matched("c=C"), matched("*12~*~*~*(~*~*~1)~*~*~2"));
        for (pattern, hits) in patterns.iter().zip(&mut hits) {
            // `C` is any carbon here, in SMARTS only one outside aromatic rings.
            let smarts = if *pattern == "C~c1ccccc1" { "[#6]~c1ccccc1" } else { pattern };
            let read = case_engine::pattern::read(pattern).unwrap();
            let fragment = case_engine::problem::FragmentSpec {
                id: "f1".into(),
                name: String::new(),
                required: true,
                atoms: read.atoms,
                bonds: read.bonds,
            };
            let ours: Vec<bool> = all.iter().map(|s| s.contains(&fragment)).collect();
            for (i, theirs) in matched(smarts).into_iter().enumerate().filter(|(i, _)| !outside[*i] && !cage[*i]) {
                assert_eq!(ours[i], theirs, "{of} {pattern}: {:?}", all[i]);
                compared += 1;
                *hits += usize::from(theirs);
            }
        }
    }
    eprintln!("{compared} compared, found {hits:?}");
    assert!(hits.iter().all(|h| *h > 0), "every pattern was found somewhere: {hits:?}");
}

/// A nitro group is there however it is written, and what is required and what is forbidden make up the whole.
#[test]
fn a_nitro_group_typed_with_charges_is_one() {
    if !has("AILSA_DESK_LSD") {
        return;
    }
    let s = session();
    formula(&s, "C2H5NO2");
    atom(&s, "C", Some(12.0), vec![3], vec![Hybrid::Sp3]);
    atom(&s, "C", Some(70.0), vec![2], vec![Hybrid::Sp3]);
    let nitrogen = atom(&s, "N", None, vec![0], vec![Hybrid::Sp, Hybrid::Sp2, Hybrid::Sp3]);
    (0..2).for_each(|_| drop(atom(&s, "O", None, vec![0], vec![Hybrid::Sp2, Hybrid::Sp3])));
    s.run(
        serde_json::from_value(json!({ "cmd": "atoms.set", "args": { "atom": nitrogen, "valence": [3, 5] } })).unwrap(),
    )
    .unwrap();
    // The only one with both oxygens at the nitrogen and the nitrogen at a carbon, without a ring.
    let nitro = |c: &case_engine::search::Candidate| {
        let near = c.assignments[0].neighbours();
        near[2].len() == 3 && near[2].iter().filter(|(to, _)| *to > 2).all(|(to, _)| near[*to].len() == 1)
    };
    let all = search(&s).1.candidates;
    let sketch = |method: &str, params: Value| ask::<Sketch>(&s, method, params);
    let block = sketch("fragments.block", json!({ "key": "nitro" })).unwrap();
    for text in ["C[N+](=O)[O-]", "[O-][N+](C)=O", "CN(=O)=O", "CN(=O)O"] {
        let read = sketch("fragments.read", json!({ "text": text })).unwrap();
        assert_eq!(read.rewritten.is_some(), text.contains('+'), "{text}");
        let mut found = Vec::new();
        for mode in [FragmentUse::Required, FragmentUse::Forbidden] {
            let (atoms, bonds) = (read.atoms.clone(), read.bonds.clone());
            let fragment = one(&s, Command::FragmentsAdd { name: text.into(), mode, atoms, bonds });
            let (run, stored) = search(&s);
            assert_eq!(run.outcome, SearchOutcome::Solutions);
            found.push(stored.candidates);
            s.run(Command::FragmentsRemove { fragments: vec![fragment] }).unwrap();
        }
        // Without charges N–O may be any single bond, as in the N-oxide of an oxaziridine.
        let most = if text == "CN(=O)O" { 2 } else { 1 };
        assert!(found[0].len() == most && found[0].iter().filter(|c| nitro(c)).count() == 1, "{text}: {:?}", found[0]);
        assert!(found[0].len() + found[1].len() == all.len() && !found[1].iter().any(nitro), "{text}");
    }
    assert_eq!(block.bonds.iter().map(|b| b.order).collect::<Vec<_>>(), [1, 2, 2]);
    // What has no counterpart without charges is refused, with the place named.
    let refused = sketch("fragments.read", json!({ "text": "CC(=O)[O-]" })).unwrap_err();
    assert!(refused.text.en.contains("“[O-]”"), "{:?}", refused.text);
}
