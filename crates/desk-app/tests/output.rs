//! What leaves the app, from the solved example. `tools/verify/check_output.py` reads the same files with other programs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{keep, session};
use desk_app::output::html::Paper;
use desk_app::output::journal::Style;
use desk_app::output::{Export, content, report, save};
use desk_app::picture::PictureWish;
use desk_core::command::Command;
use desk_core::model::{Atom, Fragment, FragmentUse, Id, Link, LinkKind, LinkStatus, Origin, SpectrumKind};
use desk_core::state::State;
use desk_core::text::Language;
use std::collections::BTreeSet;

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
    // An open point the conclusion names is not said a second time as a check.
    let named = report.checks[0].text.clone();
    let mut state = s.app.state().unwrap().all::<desk_core::model::Conclusion>().last().cloned().unwrap();
    state.open.push(desk_core::model::Statement { text: named.de.clone(), refs: vec![] });
    s.run(Command::ConclusionDeclare { kind: state.kind, key: state.key, support: state.support, open: state.open })
        .unwrap();
    let (report, _) = report::report(&s.app).unwrap();
    assert!(report.checks.iter().all(|c| c.text != named) && report.open.iter().any(|c| c.text.en == named.de));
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
