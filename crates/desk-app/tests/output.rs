//! What leaves the app, from the solved example. `tools/verify/check_output.py` reads the same files with other programs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{keep, session};
use desk_app::output::journal::Style;
use desk_app::output::{Export, content, report, save};
use desk_app::picture::PictureWish;
use desk_core::model::{LinkKind, LinkStatus, SpectrumKind};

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
    let record = desk_app::output::engine::record(&s.app, &run.id).unwrap();
    assert_eq!(record.parts.iter().map(|p| p.solutions).sum::<u32>(), run.solutions);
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
    assert!(
        acs.starts_with("1H NMR (CDCl3, 300 MHz): δ 7.31 (d, 1H, J = 2.0 Hz), 6.64 (d, 1H, J = 2.0 Hz), "),
        "{acs}"
    );
    assert!(acs.contains("13C{1H} NMR (CDCl3, 75 MHz): δ "), "{acs}");
    assert!(acs.contains("HRMS m/z: [M + H]+ Calcd for C14H19O2 219.1380; Found 219.1377."), "{acs}");

    let csv = text(Export::Shifts, "csv");
    println!("{csv}");
    keep("shifts.csv", csv.as_bytes());
    let sdf = text(Export::Structures { key: None }, "sdf");
    keep("candidates.sdf", sdf.as_bytes());
    assert_eq!(sdf.matches("$$$$").count(), 6);
    keep("candidates.smi", &get(Export::Structures { key: None }, "smi"));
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
