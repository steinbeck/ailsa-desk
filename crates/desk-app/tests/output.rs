//! What leaves the app, from the solved example. `tools/verify/check_output.py` reads the same files with other programs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{keep, session};
use desk_app::conclude::Offered;
use desk_app::output::html::Paper;
use desk_app::output::journal::Style;
use desk_app::output::{Export, content, original, report, save};
use desk_app::picture::PictureWish;
use desk_app::rpc::{Reply, handle};
use desk_app::search::LiveState;
use desk_app::settings::LiveLimits;
use desk_core::command::Command;
use desk_core::model::{
    Atom, ConclusionKind, Fragment, FragmentUse, Id, Link, LinkKind, LinkStatus, Origin, Ranking, SpectrumKind,
    Statement,
};
use desk_core::state::State;
use desk_core::text::{Language, Text};
use serde_json::json;
use spectro_io::formats::nmredata;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

#[test]
fn the_solved_example_leaves_the_app() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through();
    let run = s.solve();
    s.conclude(&run);
    s.run(desk_core::command::Command::SampleSet {
        formula: None,
        charge: None,
        solvent: None,
        exact_mass: Some(desk_core::model::ExactMass { mz: 219.1377, ion: "[M+H]+".into(), tolerance_ppm: 5.0 }),
    })
    .unwrap();
    let get = |export: Export, ending: &str| content(&s.app, &export, ending).unwrap();
    let text = |export: Export, ending: &str| String::from_utf8(get(export, ending)).unwrap();

    let (report, _) = report::report(&s.app).unwrap();
    keep("report.json", &serde_json::to_vec_pretty(&report).unwrap());
    assert_eq!(report.headline, report::Headline::Proposal);
    // The strong correlation over four bonds is held back, and the report says that the structure violates it.
    let far = report.correlations.iter().find(|c| c.snr.is_some_and(|n| (n - 269.0).abs() < 2.0)).unwrap();
    assert!(far.violated && far.bonds == Some(4), "{far:?}");
    assert!(report.mass.as_ref().unwrap().ppm.unwrap().abs() < 5.0);

    // The input of the engine leads back to the correlation, the bond and the atom each line was written for.
    let record = desk_app::output::engine::record(&s.app, Some(&run.id)).unwrap();
    assert_eq!(record.parts.iter().filter_map(|p| p.solutions).sum::<u32>(), run.solutions);
    // Nothing was changed since, so the present entries give the same input.
    let present = desk_app::output::engine::record(&s.app, None).unwrap();
    let texts =
        |r: &desk_app::output::engine::EngineRecord| r.parts.iter().map(|p| p.lines.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&record), texts(&present));
    let hmbc = |c: &&report::Correlation| c.kind == LinkKind::Hmbc && c.status == LinkStatus::Used && c.b.len() == 1;
    let used = report.correlations.iter().find(hmbc).unwrap();
    let written = |id: &desk_core::model::Id| record.parts[0].lines.iter().find(|l| l.about.as_ref() == Some(id));
    assert!(written(&used.id).is_some() && written(&far.id).is_none());
    assert!(written(&report.assumptions[0].id).unwrap().text.starts_with("BOND 1 "));

    for (style, name) in [(Style::Acs, "acs"), (Style::Rsc, "rsc"), (Style::Wiley, "wiley"), (Style::JNatProd, "jnp")] {
        for ending in ["txt", "html", "docx"] {
            keep(&format!("{name}.{ending}"), &get(Export::Journal { style, positions: false }, ending));
        }
    }
    let acs = text(Export::Journal { style: Style::Acs, positions: false }, "txt");
    println!("{acs}");
    // the lines of the furan CH beside oxygen have dented tops: a second coupling of 0.8 Hz
    assert!(
        acs.starts_with("1H NMR (CDCl3, 300 MHz): δ 7.31 (dd, 1H, J = 2.0, 0.8 Hz), 6.64 (d, 1H, J = 2.0 Hz), "),
        "{acs}"
    );
    assert!(acs.contains("13C{1H} NMR (CDCl3, 75 MHz): δ "), "{acs}");
    assert!(acs.contains("HRMS m/z: [M + H]+ Calcd for C14H19O2 219.1380; Found 219.1377."), "{acs}");

    let csv = text(Export::Shifts, "csv");
    println!("{csv}");
    keep("shifts.csv", csv.as_bytes());
    let sdf = text(Export::Structures { key: None }, "sdf");
    keep("candidates.sdf", sdf.as_bytes());
    // every candidate, and few enough that all of them were found
    assert!((1..30).contains(&run.structures), "{}", run.structures);
    assert_eq!(sdf.matches("$$$$").count(), run.structures as usize);
    keep("candidates.smi", &get(Export::Structures { key: None }, "smi"));
    for (language, name) in [(Language::En, "en"), (Language::De, "de")] {
        let html = text(Export::Report { language, paper: Paper::A4 }, "html");
        assert!(html.contains("CC1CCC2(C)C(=O)c3ccoc3CC12C") && !html.contains("<script"));
        keep(&format!("report-{name}.html"), html.as_bytes());
    }
    let sdf = get(Export::Nmredata { key: None }, "sdf");
    keep("record.nmredata.sdf", &sdf);
    a_record_comes_back(&s, &sdf);
    keep("structure.svg", &get(Export::Structure { key: None }, "svg"));
    keep("structure.png", &get(Export::Structure { key: None }, "png"));
    let peaks = s.app.state().unwrap();
    let hmbc = s.spectrum(SpectrumKind::Hmbc).id;
    let wish = Box::new(PictureWish { spectrum: hmbc.clone(), ..PictureWish::default() });
    keep("hmbc.svg", &get(Export::Picture { wish }, "svg"));
    let list: Vec<_> = peaks.all::<desk_core::model::Peak>().filter(|p| p.spectrum == hmbc).map(|p| &p.at).collect();
    keep("hmbc-peaks.json", &serde_json::to_vec(&list).unwrap());

    let path = s.folder.path().join("Tabelle ä.csv");
    std::fs::write(&path, "old").unwrap();
    save(&s.app, &Export::Shifts, &path).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), csv);
    assert_eq!(save(&s.app, &Export::Shifts, &path.with_extension("xls")).unwrap_err().code, "invalid");
    assert!(save(&s.app, &Export::Shifts, &s.folder.path().join("missing/x.csv")).is_err());
}

/// Opened in a new project, the record gives the same atoms, shifts and correlations.
/// The conclusion takes over what the app itself knows against a result. The report then says it once, in either language.
#[test]
fn what_the_conclusion_admits_is_not_said_again() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through();
    let run = s.solve();
    let found = run.structures;
    s.run(Command::CandidatesRank { run: run.id }).unwrap();
    let state = s.app.state().unwrap();
    let key = state.all::<Ranking>().last().unwrap().best[0].key.clone();
    // The search that follows every change gives up long before the one the conclusion rests on; it has no say here.
    s.app.live.settle(&s.app, &LiveLimits { on: true, seconds: 8, solutions: 2 });
    let end = Instant::now() + Duration::from_secs(30);
    while !s.app.live.now().is_some_and(|(live, _)| matches!(live.state, LiveState::Done { .. })) {
        assert!(Instant::now() < end, "the running search does not end");
        std::thread::sleep(Duration::from_millis(30));
    }
    let Reply::Json(draft) = handle(&s.app, "conclusion.draft", json!({ "key": key })).unwrap() else { panic!() };
    let words = draft.to_string();
    let complete = format!("The search was complete: {found} structures");
    assert!(words.contains(&complete) && !words.contains("incomplete"), "{words}");
    let page = |language| desk_app::output::html::document(&s.app, language, Paper::A4).unwrap();
    for (language, heading) in
        [(Language::En, "What has to be known about it"), (Language::De, "Was man dazu wissen muss")]
    {
        let offered = |list: &str| -> Vec<Statement> {
            let offers: Vec<Offered> = serde_json::from_value(draft[list].clone()).unwrap();
            offers.into_iter().map(|o| Statement { text: o.text.get(language).to_owned(), refs: o.refs }).collect()
        };
        let conclude = |open: Vec<Statement>| {
            let (kind, support) = (ConclusionKind::Proposal, offered("support"));
            s.run(Command::ConclusionDeclare { kind, key: Some(key.clone()), support, open, run: None }).unwrap();
            report::report(&s.app).unwrap().0
        };
        // Without open points everything is said by the app itself; those taken over leave the list, the others stay.
        let all = conclude(vec![]).checks;
        let report = conclude(offered("open"));
        let named = |text: &Text| report.open.iter().any(|o| o.text.get(language) == text.get(language));
        let left: Vec<&Text> = all.iter().map(|c| &c.text).filter(|t| !named(t)).collect();
        assert!(!left.is_empty() && left.len() < all.len(), "{} of {}", left.len(), all.len());
        assert_eq!(report.checks.iter().map(|c| &c.text).collect::<Vec<_>>(), left);
        assert!(page(language).contains(heading));
        // Nothing left to say: no heading without a list.
        let every = all.iter().map(|c| Statement { text: c.text.get(language).to_owned(), refs: vec![] }).collect();
        assert!(conclude(every).checks.is_empty());
        assert!(!page(language).contains(heading));
    }
}

fn a_record_comes_back(first: &common::Session, sdf: &[u8]) {
    let path = first.folder.path().join("record.nmredata.sdf");
    std::fs::write(&path, sdf).unwrap();
    let again = session();
    again.run(Command::DataImport { paths: vec![path.to_string_lossy().into_owned()] }).unwrap();
    let (old, new) = (first.app.state().unwrap(), again.app.state().unwrap());
    let atoms = |s: &State| -> Vec<_> {
        let mut list: Vec<_> = s
            .all::<Atom>()
            .map(|a| {
                let mut protons = a.proton_shifts.clone();
                protons.sort_by(f64::total_cmp);
                (a.label.clone(), a.shift.map(|v| (v * 100.0).round() as i64), a.hydrogens.allowed.clone(), protons)
            })
            .collect();
        list.sort_by(|a, b| a.0.cmp(&b.0));
        list
    };
    for (was, is) in atoms(&old).into_iter().zip(atoms(&new)) {
        assert_eq!((&was.0, was.1, &was.2, was.3.len()), (&is.0, is.1, &is.2, is.3.len()));
        // The record holds the middle of the multiplet, the atom the place of its cross-peak in the HSQC.
        assert!(was.3.iter().zip(&is.3).all(|(a, b)| (a - b).abs() < 0.012), "{was:?} {is:?}");
    }
    let links = |s: &State, used: &dyn Fn(&Link) -> bool| -> BTreeSet<_> {
        let names = |ids: &[Id]| -> BTreeSet<String> {
            ids.iter().map(|id| s.get::<Atom>(id).unwrap().label.clone()).collect()
        };
        s.all::<Link>().filter(|l| used(l)).map(|l| (l.kind, names(&l.a), names(&l.b))).collect()
    };
    let used = links(&old, &|l| l.status == LinkStatus::Used);
    assert!(used.len() > 50, "{}", used.len());
    assert_eq!(used, links(&new, &|_| true));
    assert_eq!((new.sample().formula.as_str(), new.sample().solvent.as_deref()), ("C14H18O2", Some("CDCl3")));
    let drawing = new.all::<Fragment>().next().unwrap();
    assert_eq!((drawing.mode, drawing.atoms.len(), drawing.bonds.len()), (FragmentUse::Off, 16, 18));
    // A second record would mix two compounds.
    let more = Command::DataImport { paths: vec![path.to_string_lossy().into_owned()] };
    assert_eq!(again.run(more).unwrap_err().code, "invalid");
}

#[test]
fn a_published_record_opens() {
    let s = session();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../spectro-io/tests/data/nmredata/eugenol");
    s.run(Command::DataImport { paths: vec![folder.into()] }).unwrap();
    let state = s.app.state().unwrap();
    assert_eq!(state.sample().formula, "C10H12O2");
    let methoxy = s.atom(55.955);
    assert_eq!((methoxy.hydrogens.decided(), methoxy.proton_shifts.as_slice()), (Some(3), &[3.868][..]));
    assert_eq!(methoxy.origin, Origin::Imported { by: "NMReDATA".into() });
    let hmbc: Vec<&Link> = state.all::<Link>().filter(|l| l.kind == LinkKind::Hmbc).collect();
    assert!(hmbc.len() > 10);
    // What is longer than three bonds in the structure of the record is no condition for a search.
    assert!(
        hmbc.iter().filter(|l| l.status == LinkStatus::Held).all(|l| l.basis.en.contains("bonds in its structure"))
    );
}

type Shape = (BTreeSet<(String, i64, Vec<i64>)>, BTreeSet<(String, String)>, Vec<(String, usize)>);

/// What a record says, whatever its labels are called: shifts by element, cross-peaks by the shifts they connect, and the
/// number of lines in each list.
fn shape(record: &nmredata::Record) -> Shape {
    let heavy = record.heavy_atoms();
    let near = |v: Option<f64>| v.map_or(-1, |v| (v * 1000.0).round() as i64);
    let protons = |a: &nmredata::HeavyAtom| {
        let mut all: Vec<i64> = a.proton_shifts.iter().map(|s| near(Some(*s))).collect();
        all.sort_unstable();
        all
    };
    let shifts = heavy.iter().map(|a| (format!("{}{}", a.element, a.hydrogens), near(a.shift), protons(a))).collect();
    let name = |list: &[usize]| {
        let mut names: Vec<String> =
            heavy.iter().filter(|a| list.contains(&a.index)).map(|a| near(a.shift).to_string()).collect();
        names.sort();
        names.join("|")
    };
    let peaks = record.correlations().iter().map(|c| (format!("{:?} {}", c.kind, name(&c.a)), name(&c.b))).collect();
    let mut lists: Vec<_> = record.spectra.iter().map(|l| (format!("{:?}", l.kind), l.signals.len())).collect();
    lists.sort();
    (shifts, peaks, lists)
}

/// Opened and saved again, a record keeps its own structure and everything it said, although no spectrum lies beside it and
/// nobody has concluded anything.
#[test]
fn a_record_keeps_its_structure_and_its_lists() {
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../spectro-io/tests/data/nmredata");
    for (file, smiles) in [
        ("eugenol/Classics_Eugenol.nmredata.sdf", "C=CCc1ccc(O)c(OC)c1"),
        ("cis-abienol/60004205_cis-abienol_CDCl3_298.0.nmredata.sdf", "C=CC(C)=CCC1C(C)(O)CCC2C(C)(C)CCCC21C"),
        // Two of its names stand for two signals each: H3' at 2.84 and at 7.43 ppm.
        (
            "flavanone/Compound_1_YAC_1I.nmredata.sdf",
            "COc1cc(OC)c2c(c1CC=C(C)C)OC(c1ccccc1)CC2c1c(O)c(CC=C(C)C)c2c(c1O)C(=O)CC(c1ccccc1)O2",
        ),
    ] {
        let s = session();
        if !s.has_chem() {
            eprintln!("skipped: the chemistry is missing");
            return;
        }
        let path = std::path::Path::new(samples).join(file);
        s.run(Command::DataImport { paths: vec![path.to_string_lossy().into_owned()] }).unwrap();
        let before = nmredata::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();

        let shown = original::from_file(&s.app, &s.app.state().unwrap()).unwrap().expect("the structure of the file");
        assert_eq!(shown.structure.smiles, smiles, "{file}");
        let shift = |a: &desk_app::candidates::CandidateAtom| a.observed;
        assert!(shown.structure.atoms.iter().filter_map(shift).count() >= 10, "{file}");

        let (report, _) = report::report(&s.app).unwrap();
        assert_eq!(report.headline, report::Headline::FromFile);
        assert_eq!(report.structure.unwrap().smiles, smiles);

        let out = s.folder.path().join("again.nmredata.sdf");
        let note = save(&s.app, &Export::Nmredata { key: None }, &out).unwrap().unwrap();
        // The assignment of this file counts hydrogens its structure does not have.
        assert_eq!(note.en.starts_with("22 signals"), file.starts_with("cis"), "{}", note.en);
        assert_eq!(note.en.contains("2 names"), file.starts_with("flavanone"), "{}", note.en);
        let after = nmredata::parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
        let (was, is) = (shape(&before), shape(&after));
        assert_eq!(is.0, was.0, "{file}: shifts");
        assert_eq!(is.1, was.1, "{file}: correlations");
        assert_eq!(is.2, was.2, "{file}: lines of the lists");
        // Wedges, double bonds and drawn hydrogens are those of the file; the project knows only the constitution.
        assert_eq!(after.structure.bonds, before.structure.bonds, "{file}");
        assert_eq!(after.structure.atoms.len(), before.structure.atoms.len(), "{file}");
        assert_eq!((after.smiles, after.inchi), (before.smiles, before.inchi), "{file}");
    }
}

/// What the user holds back or removes does not come back through the lists of the file.
#[test]
fn a_correlation_removed_from_a_record_stays_away() {
    let s = session();
    if !s.has_chem() {
        eprintln!("skipped: the chemistry is missing");
        return;
    }
    let file =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../spectro-io/tests/data/nmredata/eugenol/Classics_Eugenol.nmredata.sdf");
    s.run(Command::DataImport { paths: vec![file.into()] }).unwrap();
    let state = s.app.state().unwrap();
    let used: Vec<Id> = state
        .all::<Link>()
        .filter(|l| l.kind == LinkKind::Hmbc && l.status == LinkStatus::Used)
        .map(|l| l.id.clone())
        .take(2)
        .collect();
    let out = s.folder.path().join("again.nmredata.sdf");
    let peaks = || {
        let note = save(&s.app, &Export::Nmredata { key: None }, &out).unwrap();
        let record = nmredata::parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
        (record.correlations().len(), note)
    };
    let all = peaks().0;
    let status = Some(LinkStatus::Held);
    s.run(Command::LinksSet { links: vec![used[0].clone()], status, a: None, b: None, reach: None }).unwrap();
    let (left, note) = peaks();
    assert_eq!(left, all - 1);
    assert!(note.unwrap().de.contains("1 zurückgehaltene oder verworfene Korrelation fehlt"));
}

/// The assignment belongs to a structure. Without a decision for one there is nothing a record could say.
#[test]
fn no_record_without_a_conclusion() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through();
    let run = s.solve();
    let refused = content(&s.app, &Export::Nmredata { key: None }, "sdf").unwrap_err();
    assert_eq!(refused.code, "no_conclusion");
    // Whoever names a candidate has decided.
    let (report, _) = report::report(&s.app).unwrap();
    let key = report.structure.unwrap().key;
    assert!(content(&s.app, &Export::Nmredata { key: Some(key) }, "sdf").is_ok());
    s.conclude(&run);
    assert!(content(&s.app, &Export::Nmredata { key: None }, "sdf").is_ok());
}

/// The import says what it created, not what the file names, and what it left out.
#[test]
fn the_import_of_a_record_counts_what_is_there() {
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../spectro-io/tests/data/nmredata");
    for (folder, file) in [
        ("flavanone", "Compound_1_YAC_1I.nmredata.sdf"),
        ("cis-abienol", "60004205_cis-abienol_CDCl3_298.0.nmredata.sdf"),
    ] {
        let s = session();
        let path = format!("{samples}/{folder}/{file}");
        s.run(Command::DataImport { paths: vec![path.clone()] }).unwrap();
        let state = s.app.state().unwrap();
        let said = s.app.with_desk(|desk| Ok(desk.journal().entries().last().unwrap().text.clone())).unwrap();
        let counts = format!("{} atoms and {} correlations", state.all::<Atom>().count(), state.all::<Link>().count());
        assert!(said.en.contains(&counts), "{} is not {counts}", said.en);
        let source = state.all::<desk_core::model::SourceFiles>().next().unwrap().id.clone();
        let remarks = s.app.import_report(&source).unwrap().record;
        let record = nmredata::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let lines: usize = record.spectra.iter().filter(|l| l.dimensions == 2).map(|l| l.signals.len()).sum();
        let missing = lines - record.correlations().len();
        let named = remarks.iter().any(|r| r.serious && r.text.en.starts_with(&format!("{missing} cross-peaks")));
        assert_eq!(named, missing > 1, "{file}: {missing} of {lines}: {remarks:?}");
        // What the reader says about the record is not lost on the way.
        assert!(record.remarks.iter().all(|r| remarks.iter().any(|x| x.text.en == *r)), "{remarks:?}");
    }
}

/// Text of people, files and AI is text in the report, whatever it looks like.
#[test]
fn hostile_text_stays_text() {
    const EVIL: &str =
        "\"'></li></style><script>alert(1)</script><img src=x onerror=alert(1)><a href=\"javascript:1\">";
    let s = session();
    s.work_through();
    let atom = s.atom(163.11).id;
    let project =
        Command::ProjectSet { title: Some(EVIL.into()), remarks: Some(format!("{EVIL}\n@import url(http://x)")) };
    s.run(project).unwrap();
    s.run(Command::SampleSet { formula: None, charge: None, solvent: Some(EVIL.into()), exact_mass: None }).unwrap();
    let change = Command::AtomsSet {
        atom: atom.clone(),
        shift: None,
        hydrogens: Some(vec![0]),
        hybrid: None,
        charge: None,
        valence: None,
        proton_shifts: None,
    };
    s.app.run(&desk_core::model::Actor::Human, change, Some(EVIL.into())).unwrap();
    let statement = |refs| desk_core::model::Statement { text: EVIL.into(), refs };
    s.run(Command::ConclusionDeclare {
        kind: desk_core::model::ConclusionKind::NotEnoughData,
        key: None,
        support: vec![statement(vec![atom])],
        open: vec![statement(vec![])],
        run: None,
    })
    .unwrap();
    let html = content(&s.app, &Export::Report { language: Language::En, paper: Paper::Letter }, "html").unwrap();
    keep("report-hostile.html", &html);
    let html = String::from_utf8(html).unwrap();
    assert!(html.matches("&lt;script&gt;").count() >= 5, "{}", html.matches("&lt;script&gt;").count());
    for bad in ["<script", "<img", "onerror=alert(1)>", "href=\"javascript", "</style><"] {
        assert!(!html.contains(bad), "{bad}");
    }
}

#[test]
fn an_empty_project_gives_reasons_not_files() {
    let s = session();
    let (report, _) = report::report(&s.app).unwrap();
    assert_eq!(report.headline, report::Headline::NotConcluded);
    assert!(report.structure.is_none() && report.rival.is_none() && report.place.is_none());
    assert!(content(&s.app, &Export::Structures { key: None }, "sdf").is_err());
    let text = content(&s.app, &Export::Journal { style: Style::Wiley, positions: true }, "txt").unwrap();
    assert_eq!(String::from_utf8(text).unwrap().trim(), "");
}
