//! What an import says about files it cannot read, while everything else opens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::empty;
use desk_app::spectra::ImportReport;
use desk_core::command::Command;
use desk_core::model::{SourceFiles, Spectrum};
use serde_json::json;
use std::path::{Path, PathBuf};

fn samples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data")
}

fn import(b: &bench::Bench, path: &Path) -> Result<(), desk_core::exec::Refusal> {
    b.attempt(Command::DataImport { paths: vec![path.to_string_lossy().into_owned()] }).map(|_| ())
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
    assert_eq!(mnova.what, "Mnova");
    let advice = mnova.advice.as_ref().unwrap();
    assert!(advice.en.contains("File > Save As > JCAMP-DX"), "{}", advice.en);
    assert!(!advice.de.is_empty());
    let damaged: Vec<&str> = report.damaged.iter().map(|u| u.path.as_str()).collect();
    assert!(damaged.iter().any(|p| p.ends_with("empty.jdf")), "{damaged:?}");
    assert!(report.damaged.iter().all(|u| !u.what.is_empty()));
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
