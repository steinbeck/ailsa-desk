//! What an import says about files it cannot read, while everything else opens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::{empty, example, example_archive};
use desk_app::spectra::{ImportReport, SpectrumWords};
use desk_core::command::Command;
use desk_core::model::{SourceFiles, Spectrum, SpectrumKind};
use serde_json::json;
use std::path::{Path, PathBuf};

fn samples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data")
}

fn import(b: &bench::Bench, path: &Path) -> Result<(), desk_core::exec::Refusal> {
    import_all(b, &[path.to_owned()])
}

fn import_all(b: &bench::Bench, paths: &[PathBuf]) -> Result<(), desk_core::exec::Refusal> {
    let paths = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    b.attempt(Command::DataImport { paths }).map(|_| ())
}

/// The report of the import that came last.
fn last_report(b: &bench::Bench) -> ImportReport {
    let source = b.app.state().unwrap().all::<SourceFiles>().last().unwrap().id.clone();
    serde_json::from_value(b.ask("import.report", json!({ "source": source }))).unwrap()
}

/// The first `part` of a file, 0 for an emptied one.
fn cut(from: &Path, to: &Path, part: f64) {
    let whole = std::fs::read(from).unwrap();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let keep = (whole.len() as f64 * part) as usize;
    std::fs::write(to, &whole[..keep]).unwrap();
}

#[test]
fn one_bad_file_does_not_spoil_the_folder() {
    let b = empty();
    let folder = b.folder.path().join("Messung");
    std::fs::create_dir(&folder).unwrap();
    std::fs::copy(samples().join("jcamp/infrared/ir.dx"), folder.join("good.dx")).unwrap();
    let whole = std::fs::read(samples().join("mzml/made-up-plain/plain.mzML")).unwrap();
    std::fs::write(folder.join("cut.mzML"), &whole[..whole.len() / 9]).unwrap();
    std::fs::write(folder.join("empty.jdf"), b"").unwrap();
    std::fs::write(folder.join("result.mnova"), b"Mestrelab Research S.L. and some more bytes").unwrap();
    std::fs::write(folder.join("notes.txt"), b"nothing to read here").unwrap();
    import(&b, &folder).unwrap();
    let state = b.app.state().unwrap();
    assert!(state.all::<Spectrum>().any(|s| s.path == "good.dx" || s.path.ends_with("/good.dx")));
    let source = state.all::<SourceFiles>().next().unwrap().id.clone();
    let report: ImportReport = serde_json::from_value(b.ask("import.report", json!({ "source": source }))).unwrap();
    let mnova = report.recognised.iter().find(|u| u.path.ends_with("result.mnova")).unwrap();
    assert_eq!(mnova.what.en, "Mnova");
    let advice = mnova.advice.as_ref().unwrap();
    assert!(advice.en.contains("File > Save As > JCAMP-DX"), "{}", advice.en);
    assert!(!advice.de.is_empty());
    let damaged: Vec<&str> = report.damaged.iter().map(|u| u.path.as_str()).collect();
    assert!(damaged.iter().any(|p| p.ends_with("empty.jdf")), "{damaged:?}");
    assert!(report.damaged.iter().all(|u| !u.what.en.is_empty() && u.what.en != u.what.de), "{:?}", report.damaged);
    assert_eq!(damaged.iter().filter(|p| p.ends_with("cut.mzML")).count(), 1, "one line for each file: {damaged:?}");
}

#[test]
fn a_file_of_another_program_alone_is_explained() {
    let b = empty();
    let file = b.folder.path().join("result.mnova");
    std::fs::write(&file, b"Mestrelab Research S.L. and some more bytes").unwrap();
    let refusal = import(&b, &file).unwrap_err();
    assert_eq!(refusal.code, "no_spectra");
    assert!(
        refusal.text.en.contains("written by Mnova") && refusal.text.en.contains("File > Save As"),
        "{}",
        refusal.text.en
    );
    assert_eq!(b.steps(), 0);
}

#[test]
fn an_infrared_spectrum_is_one_spectrum() {
    let b = empty();
    import(&b, &samples().join("jcamp/infrared/ir.dx")).unwrap();
    let said = b.app.with_desk(|desk| Ok(desk.journal().entries().last().map(|e| e.text.en.clone()))).unwrap();
    assert_eq!(said.as_deref(), Some("Opened “ir.dx”: 1 spectrum"));
}

/// Whoever drops ten files does not want to find out by trial which one keeps the other nine out.
#[test]
fn an_unreadable_file_does_not_keep_the_others_out() {
    let b = empty();
    let at = |name: &str| b.folder.path().join(name);
    std::fs::write(at("brief.txt"), b"Dear colleague").unwrap();
    std::fs::write(at("result.mnova"), b"Mestrelab Research S.L. and some more bytes").unwrap();
    std::fs::copy(samples().join("jcamp/infrared/ir.dx"), at("one.dx")).unwrap();
    std::fs::copy(samples().join("jcamp/infrared/ir.dx"), at("two.dx")).unwrap();
    import_all(&b, &[at("brief.txt"), at("one.dx"), at("result.mnova"), at("gone.dx"), at("two.dx")]).unwrap();

    let state = b.app.state().unwrap();
    let paths: Vec<String> = state.all::<Spectrum>().map(|s| s.path.clone()).collect();
    assert_eq!(paths, ["one.dx", "two.dx"]);
    let others = last_report(&b).others;
    assert_eq!(others.iter().map(|u| u.path.as_str()).collect::<Vec<_>>(), ["brief.txt", "result.mnova", "gone.dx"]);
    assert_eq!(others[0].what.de, "keine Spektren, die die App kennt");
    assert!(others[1].what.en.contains("Mnova") && others[1].advice.is_some());
    assert!(others[2].what.de.contains("nicht vorhanden"), "{:?}", others[2].what);
    let said = b.app.with_desk(|desk| Ok(desk.journal().entries().last().map(|e| e.text.clone()))).unwrap().unwrap();
    assert_eq!(said.en, "Opened “two.dx”: 1 spectrum; 3 other files could not be opened");

    // Nothing of several: every reason is given, and nothing is written down.
    let steps = b.steps();
    let refusal = import_all(&b, &[at("brief.txt"), at("gone.dx")]).unwrap_err();
    assert!(
        refusal.text.de.contains("brief.txt") && refusal.text.de.contains("nicht vorhanden"),
        "{}",
        refusal.text.de
    );
    assert_eq!(b.steps(), steps);
}

/// An emptied file has nothing left to be recognised by except its name.
#[test]
fn an_emptied_file_is_named_whatever_its_format() {
    let b = empty();
    let folder = b.folder.path().join("emptied");
    std::fs::create_dir(&folder).unwrap();
    let names = ["a.dx", "b.jdx", "c.jdf", "d.nmrML", "e.mzML", "f.nmredata.sdf", "g.ft1", "h.ft2"];
    for name in names {
        std::fs::write(folder.join(name), b"").unwrap();
    }
    std::fs::write(folder.join("notes.txt"), b"").unwrap();
    std::fs::copy(samples().join("jcamp/infrared/ir.dx"), folder.join("good.dx")).unwrap();
    import(&b, &folder).unwrap();
    let report = last_report(&b);
    let mut found: Vec<&str> = report.damaged.iter().map(|u| u.path.rsplit('/').next().unwrap()).collect();
    found.sort_unstable();
    assert_eq!(found, names);
    assert!(report.damaged.iter().all(|u| u.what.de == "die Datei ist leer"), "{:?}", report.damaged);

    let alone = import(&b, &folder.join("a.dx")).unwrap_err();
    assert!(alone.text.en.contains("the file is empty"), "{}", alone.text.en);
}

/// Half a spectrum looks like a spectrum. That it is not has to be said where it is looked at.
#[test]
fn half_a_file_is_said_to_be_half_in_both_languages() {
    let b = empty();
    let half = b.folder.path().join("half.dx");
    cut(&samples().join("jcamp/infrared/ir.dx"), &half, 0.6);
    import_all(&b, &[samples().join("jcamp/infrared/ir.dx"), half]).unwrap();
    let words: Vec<SpectrumWords> = serde_json::from_value(b.ask("spectra.words", json!(null))).unwrap();
    let serious = |n: usize| words[n].remarks.iter().filter(|r| r.serious).collect::<Vec<_>>();
    assert_eq!(serious(0).len(), 0, "{:?}", words[0].remarks);
    assert_eq!(serious(1).len(), 1, "{:?}", words[1].remarks);
    let text = &serious(1)[0].text;
    assert!(text.en.contains("the file is incomplete") && text.de.contains("ist unvollständig"), "{text:?}");
    assert!(words.iter().all(|w| w.basis.en != w.basis.de), "{:?}", words[0].basis);
}

/// What was not looked at is named as well: an archive in the folder, and a link that leads out of it.
#[cfg(unix)]
#[test]
fn archives_within_and_links_are_named() {
    let b = empty();
    let folder = b.folder.path().join("measured");
    std::fs::create_dir(&folder).unwrap();
    std::fs::copy(samples().join("jcamp/infrared/ir.dx"), folder.join("good.dx")).unwrap();
    std::fs::write(folder.join("measurement.zip"), [&b"PK\x03\x04"[..], &[0; 40]].concat()).unwrap();
    std::fs::write(b.folder.path().join("elsewhere.dx"), b"##TITLE=").unwrap();
    std::os::unix::fs::symlink(b.folder.path().join("elsewhere.dx"), folder.join("link.dx")).unwrap();
    import(&b, &folder).unwrap();
    let report = last_report(&b);
    let named = |name: &str| report.damaged.iter().find(|u| u.path == name).map(|u| u.what.de.as_str());
    assert!(named("measurement.zip").unwrap().contains("öffne die ZIP-Datei selbst"), "{:?}", report.damaged);
    assert!(named("link.dx").unwrap().contains("Verweis"), "{:?}", report.damaged);
}

#[test]
fn what_is_not_there_is_said_once() {
    let b = bench::empty();
    let paths = vec![b.folder.path().join("Messung").to_string_lossy().into_owned()];
    let text = b.attempt(desk_core::command::Command::DataImport { paths }).unwrap_err().text;
    assert_eq!(text.en, "“Messung” cannot be opened: it does not exist.");
    assert_eq!(text.de, "„Messung“ lässt sich nicht öffnen: es ist nicht vorhanden.");
}

/// As after the rescue of a damaged project: the files of one spectrum are gone, those of the others are there.
#[test]
fn a_spectrum_whose_files_are_lost_says_so_and_what_helps() {
    let b = example();
    let file = b.folder.path().join("example.ailsadesk");
    b.app.save_as(&file).unwrap();
    let (carbon, proton) = (b.spectrum(SpectrumKind::Carbon), b.spectrum(SpectrumKind::Proton));
    let source: SourceFiles = b.get(&carbon.source);
    let own = source.files.iter().filter(|f| f.path.starts_with(&format!("{}/", carbon.path))).collect::<Vec<_>>();
    assert!(!own.is_empty() && own.len() < source.files.len(), "{} of {}", own.len(), source.files.len());
    let db = rusqlite::Connection::open(&file).unwrap();
    for file in own {
        db.execute("DELETE FROM files WHERE sha256 = ?1", [&file.sha256]).unwrap();
    }
    drop(db);
    b.app.finish();
    b.app.open_project(&file).unwrap();

    let refusal = b.app.spectrum_data(&carbon.id).unwrap_err();
    assert_eq!(refusal.code, "lost");
    // Looking is no change, so nothing is said about one.
    assert!(!refusal.text.en.contains("change") && !refusal.text.de.contains("Änderung"), "{refusal}");
    assert!(refusal.text.en.contains("lost") && refusal.text.en.contains("Open the original again"), "{refusal}");
    assert!(refusal.text.de.contains("verloren") && refusal.text.de.contains("Öffne das Original"), "{refusal}");
    b.app.spectrum_data(&proton.id).expect("the files of this one are there");
    let clean = b.folder.path().join("clean.ailsadesk");
    let refusal = desk_app::output::clean::save(&b.app, &clean).unwrap_err();
    assert!(
        refusal.text.en.contains("copy was not made") && refusal.text.en.contains("Open the originals"),
        "{refusal}"
    );

    // What the sentence promises.
    b.run(Command::DataImport { paths: vec![example_archive().to_string_lossy().into_owned()] });
    b.app.spectrum_data(&carbon.id).expect("the original has them");
    desk_app::output::clean::save(&b.app, &clean).expect("nothing is missing any more");
}
