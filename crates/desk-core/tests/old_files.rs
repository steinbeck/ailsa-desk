//! Projects written by earlier versions open in this one with everything in them.
//!
//! `tests/data/` holds one project for each version of the file format, written by the app of that time and never changed
//! afterwards, and beside it what it contains. A new version of the format gets a file of its own before the code is changed:
//! `cargo test -p desk-core --test old_files -- --ignored write_the_sample`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{
    Actor, AiRole, AiRun, AiState, AtomSet, AxisInfo, Baseline, Combination, ConclusionKind, Count, DataKind,
    DimRecipe, EngineRun, Entity, ExactMass, FragmentAtom, FragmentBond, FragmentUse, Hybrid, Kind, LinkKind,
    LinkStatus, Lookup, Multiplet, Origin, Peak, PeakRole, Range, Ranked, Ranking, Recipe, Removed, ReviewVerdict,
    RunState, SearchOutcome, SearchSettings, SourceFiles, Spectrum, SpectrumKind, Statement, StoredFile, Usage,
    Verdict, Version, Window,
};
use desk_core::state::Transaction;
use desk_core::store::{FORMAT, Store, StoreError};
use desk_core::text::Text;
use std::cell::Cell;
use std::path::{Path, PathBuf};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn text(en: &str, de: &str) -> Text {
    Text::new(en.to_owned(), de.to_owned())
}

fn ai() -> Actor {
    Actor::Ai { run: "ai1".into(), model: "model-1".into() }
}

/// What the app records beside the commands of people.
fn fact(desk: &mut Desk, what: &str, work: impl FnOnce(&mut Transaction<'_>)) {
    let said = text(&format!("The app recorded: {what}"), &format!("Die App hielt fest: {what}"));
    let work = |tx: &mut Transaction<'_>| -> Result<Done, Refusal> {
        work(tx);
        Ok(Done::new(said))
    };
    desk.record(&Actor::App, Command::AppRecord { what: what.into() }, None, work).unwrap();
}

/// A small made-up case in which every kind of entity occurs, with people, an AI and the app at work.
fn fill(desk: &mut Desk) {
    let me = Actor::Human;
    let run = |desk: &mut Desk, who: &Actor, command: Command, why: &str| {
        let why = (!why.is_empty()).then(|| why.to_owned());
        let created = desk.run(who, command, why).unwrap().created;
        let step = desk.journal().last_step();
        desk.guard().saw("ai1", step);
        created
    };
    run(
        desk,
        &me,
        Command::ProjectSet { title: Some("Prüfung „Übung“ 1".into()), remarks: Some("made up".into()) },
        "",
    );
    let mass = ExactMass { mz: 151.1117, ion: "[M+H]+".into(), tolerance_ppm: 5.0 };
    let sample = Command::SampleSet {
        formula: Some("C10H14O".into()),
        charge: Some(0),
        solvent: Some("CDCl3".into()),
        exact_mass: Some(mass),
    };
    run(desk, &me, sample, "from the mass");

    // An imported folder with one spectrum, processed here, and what was marked in it.
    let content = b"not a real spectrum, only a file\n".repeat(20);
    let sha256 = desk.store().put_file(&content).unwrap();
    let axis = |nucleus: &str, size, first, last, mhz| AxisInfo {
        nucleus: Some(nucleus.into()),
        unit: "ppm".into(),
        size,
        first,
        last,
        mhz: Some(mhz),
    };
    let dim = |window| DimRecipe { window, size: 2048, phase0: 12.5, phase1: -3.0, pivot: 0.4, magnitude: false };
    fact(desk, "import", |tx| {
        let (source, carbon, hmbc) = (tx.new_id(Kind::Source), tx.new_id(Kind::Spectrum), tx.new_id(Kind::Spectrum));
        let file = StoredFile { path: "1/fid".into(), bytes: content.len() as u64, sha256: sha256.clone() };
        tx.put(SourceFiles { id: source.clone(), name: "Messung <b>1</b>".into(), files: vec![file] });
        let spectrum = Spectrum {
            id: carbon.clone(),
            source: source.clone(),
            path: "1".into(),
            label: "13C".into(),
            title: Some("text from outside".into()),
            kind: SpectrumKind::Carbon,
            kind_basis: "pulse sequence zgpg30".into(),
            kind_origin: Origin::Measured,
            solvent: Some("CDCl3".into()),
            pulse_sequence: Some("zgpg30".into()),
            edited: None,
            non_uniform: false,
            versions: vec![
                Version { part: "fid".into(), raw: true, recipe: None, doubt: None },
                Version {
                    part: "own".into(),
                    raw: false,
                    recipe: Some(Recipe {
                        dims: vec![dim(Window::Exponential { hz: 1.0 })],
                        baseline: Baseline::Smooth { stiffness: 1e6 },
                    }),
                    doubt: None,
                },
            ],
            shown: 1,
            axes: vec![axis("13C", 65536, 220.0, -10.0, 125.76)],
            reference: vec![0.07],
            reference_basis: Some("CDCl3 at 77.16".into()),
            noise: Some(3.5),
            remarks: vec!["a remark".into()],
        };
        tx.put(Spectrum {
            id: hmbc.clone(),
            path: "2".into(),
            label: "HMBC".into(),
            title: None,
            kind: SpectrumKind::Hmbc,
            edited: Some(false),
            non_uniform: true,
            versions: vec![Version { part: "pdata/1".into(), raw: false, recipe: None, doubt: None }],
            shown: 0,
            axes: vec![axis("13C", 1024, 210.0, 0.0, 125.76), axis("1H", 2048, 10.0, 0.0, 500.13)],
            reference: vec![0.0, 0.0],
            reference_basis: None,
            noise: None,
            remarks: Vec::new(),
            ..spectrum.clone()
        });
        tx.put(spectrum);
        for (at, role, hint) in [
            (vec![148.2], PeakRole::Signal, None),
            (vec![77.16], PeakRole::Solvent, Some(text("position of CDCl3", "Lage von CDCl3"))),
        ] {
            let id = tx.new_id(Kind::Peak);
            let origin = Origin::computed("pick", "10 times the noise");
            tx.put(Peak {
                id,
                spectrum: carbon.clone(),
                at,
                height: 812.5,
                snr: Some(230.0),
                width_hz: Some(1.8),
                role,
                hint,
                origin,
            });
        }
        let id = tx.new_id(Kind::Range);
        let multiplet =
            Some(Multiplet { shift: 2.85, pattern: "sept".into(), couplings: vec![6.9], spacing: None, note: None });
        tx.put(Range {
            id,
            spectrum: carbon,
            from: 3.0,
            to: 2.7,
            area: 1.02,
            line: None,
            protons: Some(1.0),
            multiplet,
            atoms: Vec::new(),
            origin: Origin::Human,
        });
    });

    // What is supposed about the molecule.
    let atom = |element: &str, shift, hydrogens: &[u8], hybrid: &[Hybrid], proton_shifts: &[f64]| Command::AtomsAdd {
        element: element.into(),
        shift,
        hydrogens: hydrogens.to_vec(),
        hybrid: hybrid.to_vec(),
        proton_shifts: proton_shifts.to_vec(),
        peak: None,
    };
    let a = run(desk, &me, atom("C", Some(148.2), &[0], &[Hybrid::Sp2], &[]), "").remove(0);
    let b = run(desk, &me, atom("C", Some(33.4), &[1, 3], &[Hybrid::Sp3], &[2.85]), "").remove(0);
    let o = run(desk, &me, atom("O", None, &[1], &[Hybrid::Sp3], &[]), "").remove(0);
    let link = |a, b, status, reach| Command::LinksAdd { kind: LinkKind::Hmbc, a: vec![a], b: vec![b], status, reach };
    let first = run(desk, &me, link(a.clone(), b.clone(), LinkStatus::Used, None), "").remove(0);
    run(desk, &me, link(a.clone(), b.clone(), LinkStatus::Held, Some([2, 4])), "weak, could span four bonds");
    run(desk, &me, Command::BondsAdd { a: a.clone(), b: o.clone() }, "a phenol");
    for of in [AtomSet::Element { symbol: "O".into() }, AtomSet::Atoms { ids: vec![b.clone()] }] {
        run(desk, &me, Command::RulesAdd { atoms: vec![a.clone()], count: Count::AtMost, n: 1, of }, "");
    }
    let fragment =
        |is, x| FragmentAtom { element: "C".into(), hybrid: vec![Hybrid::Sp3], hydrogens: vec![], is, x, y: 0.5 };
    let fragments = Command::FragmentsAdd {
        name: "isopropyl".into(),
        mode: FragmentUse::Required,
        atoms: vec![fragment(Some(b.clone()), 0.0), fragment(None, 1.0)],
        bonds: vec![FragmentBond { a: 0, b: 1, order: 1 }],
    };
    run(desk, &me, fragments, "");
    let search = Command::SearchSet {
        engine: None,
        time_limit_s: Some(90),
        max_solutions: None,
        long_range: Some(1),
        forbidden_rings: Some(vec![3, 4]),
        bredt: Some(true),
        max_combinations: None,
        extra_lsd: None,
    };
    run(desk, &me, search, "");

    // An AI at work, with the agreement to send data and a transcript.
    let consent = Command::ConsentGive {
        recipient: "Somebody".into(),
        address: "localhost:11434".into(),
        kinds: DataKind::ALL.to_vec(),
    };
    run(desk, &me, consent, "");
    let helper = |state, told| AiRun {
        id: "ai1".into(),
        role: AiRole::Solver,
        about: None,
        provider: "Test".into(),
        service: "test".into(),
        recipient: "Somebody".into(),
        address: "localhost:11434".into(),
        model: "model-1".into(),
        effort: Some("high".into()),
        strategy: "1".into(),
        state,
        usage: Usage { input_tokens: 1200, output_tokens: 80, cost_usd: Some(0.02), requests: 3, ..Usage::default() },
        limit_usd: Some(5.0),
        limit_tokens: None,
        told,
    };
    let told = desk.journal().last_step();
    fact(desk, "ai", |tx| {
        assert_eq!(tx.new_id(Kind::AiRun).as_str(), "ai1");
        tx.put(helper(AiState::Running, told));
    });
    desk.store()
        .add_line("ai1", r#"{"line":"text","n":1,"at":"2026-12-28T12:00:30Z","text":"I look at the HMBC first."}"#)
        .unwrap();
    let step = desk.journal().last_step();
    desk.guard().saw("ai1", step);
    let hold =
        Command::LinksSet { links: vec![first], status: Some(LinkStatus::Held), a: None, b: None, reach: Some([2, 3]) };
    let cosy = Command::LinksAdd {
        kind: LinkKind::Cosy,
        a: vec![b.clone()],
        b: vec![o.clone()],
        status: LinkStatus::Held,
        reach: None,
    };
    let link_of_ai = run(desk, &ai(), cosy, "seen in the COSY").remove(0);
    run(desk, &me, hold, "not sure");
    run(
        desk,
        &ai(),
        Command::NotesAdd { about: Some(link_of_ai), text: "Check <script>alert(1)</script> this.".into() },
        "",
    );
    fact(desk, "ai", |tx| tx.put(helper(AiState::Finished, told + 3)));

    // A search with its result, a judgement and a conclusion that is examined.
    let settings = desk.state().get::<SearchSettings>(&SearchSettings::ID.into()).cloned().unwrap();
    let of_step = desk.journal().last_step();
    desk.store().put_artefact("r1", "input.json", "application/json", b"{\"combinations\":[]}").unwrap();
    desk.store().put_artefact("r1", "candidates.json", "application/json", b"{\"structures\":[]}").unwrap();
    fact(desk, "search", |tx| {
        let id = tx.new_id(Kind::Run);
        tx.put(EngineRun {
            id: id.clone(),
            engine: "lsd".into(),
            engine_version: "3.5.3".into(),
            state: RunState::Done,
            outcome: SearchOutcome::Solutions,
            settings,
            of_step,
            problem: "0123abcd".into(),
            combinations: vec![Combination {
                choices: vec!["C-2: CH".into()],
                outcome: SearchOutcome::Solutions,
                solutions: 4,
                seconds: 0.3,
                message: None,
            }],
            combinations_skipped: 0,
            solutions: 4,
            structures: 2,
            removed: vec![Removed { count: 2, because: "longer than allowed".into() }],
            seconds: 0.4,
            manual_input: false,
            unused: Vec::new(),
            origin: Origin::Human,
        });
        let ranking = tx.new_id(Kind::Ranking);
        let best = Ranked {
            rank: 1,
            key: "RECUKUPTGUEGMW-UHFFFAOYSA-N".into(),
            smiles: "CC(C)c1ccc(C)cc1O".into(),
            mean_deviation: 1.4,
            largest_deviation: 3.9,
            largest_at: Some(a.clone()),
            support: 0.8,
            tied: false,
        };
        tx.put(Ranking {
            id: ranking,
            run: id,
            predictor: "test 1".into(),
            solvent: Some("CDCl3".into()),
            best: vec![best],
            total: 2,
            origin: Origin::computed("rank", ""),
        });
        let id = tx.new_id(Kind::Lookup);
        tx.put(Lookup {
            id,
            by: Actor::Human,
            allowed: true,
            signals: 10,
            formula: Some("C10H14O".into()),
            tolerance: Some(2.0),
            database: "test".into(),
            conclusion: None,
        });
    });
    let key = "RECUKUPTGUEGMW-UHFFFAOYSA-N".to_owned();
    let judge =
        Command::CandidatesJudge { key: key.clone(), verdict: Some(Verdict::Favoured), reason: "smells right".into() };
    run(desk, &me, judge, "");
    let because = Statement { text: "all shifts within 4 ppm".into(), refs: vec![a.clone()] };
    let declare = Command::ConclusionDeclare {
        kind: ConclusionKind::Proposal,
        key: Some(key),
        support: vec![because.clone()],
        open: vec![Statement { text: "the isomer is close".into(), refs: vec![] }],
        run: None,
    };
    let conclusion = run(desk, &me, declare, "").remove(0);
    let review = Command::ReviewRecord { conclusion, verdict: ReviewVerdict::Objections, findings: vec![because] };
    run(desk, &me, review, "");

    // Changes of mind.
    run(desk, &me, Command::NotesAdd { about: None, text: "one too many".into() }, "");
    desk.undo(&me).unwrap();
    desk.redo(&me).unwrap();
    desk.undo(&me).unwrap();
    let extra = desk.journal().last_step() + 1;
    run(desk, &me, atom("C", Some(20.0), &[3], &[Hybrid::Sp3], &[]), "");
    run(desk, &me, Command::NotesAdd { about: Some(o), text: "exchangeable".into() }, "");
    desk.withdraw(&me, extra).unwrap();
}

/// Everything a project says, for comparison: the steps without their changes, and what is left at the end.
fn content(desk: &Desk) -> serde_json::Value {
    let steps: Vec<_> = desk
        .journal()
        .entries()
        .iter()
        .map(|e| serde_json::json!({ "step": e.step, "at": e.at, "actor": e.actor, "kind": e.kind, "why": e.why, "text": e.text }))
        .collect();
    serde_json::json!({ "steps": steps, "entities": desk.state().entities().collect::<Vec<_>>() })
}

#[test]
#[ignore = "writes the sample of the present format"]
fn write_the_sample() {
    let path = data().join(format!("format-{FORMAT}.ailsadesk"));
    let second = Cell::new(0);
    let clock = move || {
        second.set(second.get() + 1);
        format!("2026-12-28T12:{:02}:{:02}Z", second.get() / 60, second.get() % 60)
    };
    let mut desk = Desk::new(Store::create(&path).unwrap(), Box::new(clock)).unwrap();
    fill(&mut desk);
    let kinds: Vec<Kind> = desk.state().entities().map(|e: &std::sync::Arc<Entity>| e.kind()).collect();
    assert!(Kind::ALL.iter().all(|k| kinds.contains(k)), "every kind of entity occurs");
    std::fs::write(path.with_extension("json"), serde_json::to_string_pretty(&content(&desk)).unwrap()).unwrap();
}

/// Whether everything in `expected` is in `found`; fields added by later versions do not matter.
fn contains(found: &serde_json::Value, expected: &serde_json::Value, at: &str) {
    use serde_json::Value::{Array, Object};
    match (found, expected) {
        (Object(found), Object(expected)) => {
            for (key, value) in expected {
                let found = found.get(key).unwrap_or_else(|| panic!("{at}.{key} is gone"));
                contains(found, value, &format!("{at}.{key}"));
            }
        }
        (Array(found), Array(expected)) => {
            assert_eq!(found.len(), expected.len(), "{at}");
            for (n, (found, expected)) in found.iter().zip(expected).enumerate() {
                contains(found, expected, &format!("{at}[{n}]"));
            }
        }
        _ => assert_eq!(found, expected, "{at}"),
    }
}

fn clock() -> desk_core::desk::Clock {
    Box::new(|| "2027-01-01T00:00:00Z".into())
}

fn sample(format: i32) -> PathBuf {
    data().join(format!("format-{format}.ailsadesk"))
}

#[test]
fn projects_of_all_earlier_formats_open_with_everything_in_them() {
    for format in 1..=FORMAT {
        let original = std::fs::read(sample(format)).unwrap();
        let expected: serde_json::Value =
            serde_json::from_slice(&std::fs::read(sample(format).with_extension("json")).unwrap()).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("old.ailsadesk");
        std::fs::write(&file, &original).unwrap();

        // Looking at it changes nothing.
        let seen = Store::look(&file).unwrap();
        assert_eq!(seen.format(), format);
        seen.check().unwrap();
        contains(&content(&Desk::new(seen, clock()).unwrap()), &expected, "looked at");
        assert_eq!(std::fs::read(&file).unwrap(), original);

        if format < FORMAT {
            assert!(matches!(Store::open(&file), Err(StoreError::Old { found }) if found == format));
        }
        assert_eq!(Store::upgrade(&file).unwrap(), format);
        assert_eq!(Store::upgrade(&file).unwrap(), FORMAT, "the second time there is nothing to do");
        let mut desk = Desk::new(Store::open(&file).unwrap(), clock()).unwrap();
        desk.store().check().unwrap();
        assert_eq!(desk.damage(), None);
        contains(&content(&desk), &expected, "upgraded");

        let source = desk.state().all::<SourceFiles>().next().unwrap().files[0].clone();
        assert_eq!(desk.store().file(&source.sha256).unwrap().len() as u64, source.bytes);
        assert!(desk.store().artefact("r1", "candidates.json").unwrap().unwrap().starts_with(b"{"));
        assert_eq!(desk.store().lines("ai1", 0).unwrap().len(), 1);

        // Work goes on, also backwards into the old steps.
        let steps = desk.journal().last_step();
        desk.run(&Actor::Human, Command::NotesAdd { about: None, text: "new".into() }, None).unwrap();
        for _ in 0..3 {
            desk.undo(&Actor::Human).unwrap();
        }
        drop(desk);
        let again = Desk::new(Store::open(&file).unwrap(), clock()).unwrap();
        assert_eq!((again.damage(), again.journal().last_step()), (None, steps + 4));
    }
}

#[test]
fn an_upgrade_happens_completely_or_not_at_all() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("old.ailsadesk");
    std::fs::copy(sample(1), &file).unwrap();
    // A step that is no text cannot be taken over.
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute("UPDATE journal SET entry = x'ff00' WHERE step = 12", []).unwrap();
    drop(db);
    let before = std::fs::read(&file).unwrap();
    assert!(Store::upgrade(&file).is_err());
    assert_eq!(Store::look(&file).unwrap().format(), 1);
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// Replaces text in a step as another version of the app would have written it, checksum included.
fn rewrite(file: &Path, step: u32, change: impl FnOnce(&mut serde_json::Value)) {
    let db = rusqlite::Connection::open(file).unwrap();
    let json: String = db.query_row("SELECT entry FROM journal WHERE step = ?1", [step], |r| r.get(0)).unwrap();
    let mut entry = serde_json::from_str(&json).unwrap();
    change(&mut entry);
    let json = entry.to_string();
    let sum = desk_core::store::sha256_hex(json.as_bytes());
    db.execute("UPDATE journal SET entry = ?1, sha256 = ?2 WHERE step = ?3", rusqlite::params![json, sum, step])
        .unwrap();
}

#[test]
fn what_a_step_did_counts_not_what_its_command_was_called() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("other.ailsadesk");
    std::fs::copy(sample(FORMAT), &file).unwrap();
    let expected = Desk::new(Store::look(&file).unwrap(), clock()).unwrap().state().clone();
    let steps = Desk::new(Store::look(&file).unwrap(), clock()).unwrap().journal().last_step();
    // Not known at all; known with arguments that no longer fit; a field nobody knows.
    rewrite(&file, 1, |e| e["command"] = serde_json::json!({ "cmd": "project.baptise", "args": { "name": 7 } }));
    rewrite(&file, 2, |e| e["command"]["args"] = serde_json::json!({ "formula": ["C", 10] }));
    rewrite(&file, 4, |e| e["changes"][0]["after"]["colour"] = "blue".into());
    let mut desk = Desk::new(Store::open(&file).unwrap(), clock()).unwrap();
    assert_eq!(desk.damage(), None);
    assert_eq!(desk.state(), &expected);
    assert_eq!(desk.journal().last_step(), steps);
    let first = &desk.journal().entries()[0].command;
    assert_eq!((first.name(), first.known()), ("project.baptise", None));
    // It stays, whatever it was; those after it can still be undone.
    assert!(desk.withdraw(&Actor::Human, 1).is_err());
    let mut undone = 0;
    while desk.undo(&Actor::Human).is_ok() {
        undone += 1;
    }
    assert!(undone > 5, "{undone}");
}
