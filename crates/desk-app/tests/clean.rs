//! The copy to pass on: numbers as before, names gone, on the sample files of all formats.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, session};
use desk_app::output::clean;
use desk_core::command::Command;
use desk_core::model::{SourceFiles, Spectrum};
use desk_core::store::Store;
use std::path::{Path, PathBuf};

fn samples(format: &str) -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data").join(format);
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    all
}

/// Everything the file holds, unpacked: the record and all files.
fn everything(path: &Path, s: &Session) -> String {
    let store = Store::open(path).unwrap();
    let mut all = serde_json::to_string(&store.load().unwrap().entries).unwrap();
    for source in s.app.state().unwrap().all::<SourceFiles>() {
        for file in &source.files {
            all += &String::from_utf8_lossy(&store.file(&file.sha256).unwrap());
        }
        all += &String::from_utf8_lossy(&store.artefact(source.id.as_str(), "finds.json").unwrap().unwrap_or_default());
    }
    all
}

/// Titles, and names of folders that are more than numbers or usual words.
fn names_in(s: &Session) -> Vec<String> {
    let state = s.app.state().unwrap();
    let titles = state
        .all::<Spectrum>()
        .filter_map(|x| x.title.clone())
        .flat_map(|t| t.lines().map(|l| l.trim().to_owned()).collect::<Vec<_>>());
    let sources = state.all::<SourceFiles>().map(|x| x.name.clone());
    let mut all: Vec<String> = titles.chain(sources).filter(|n| n.len() > 5).collect();
    all.sort();
    all.dedup();
    all
}

/// The sample under a name as people give it, so that it can be told from the words of the record.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target)
        } else {
            std::fs::copy(entry.path(), target).map(|_| ()).unwrap()
        }
    }
}

fn clean_copy(folder: &Path) -> (Session, Session, clean::Cleaned, PathBuf) {
    let s = session();
    let named = s.folder.path().join("Norpinguisone 7");
    copy(folder, &named);
    s.run(Command::DataImport { paths: vec![named.to_string_lossy().into_owned()] }).unwrap();
    s.app.with_desk(|desk| Ok(desk.store().add_line("ai1", "\"the transcript\"").map(|_| ())?)).unwrap();
    let path = s.folder.path().join("to pass on.ailsadesk");
    let cleaned = clean::save(&s.app, &path).unwrap();
    let again = session();
    again.app.open_project(&path).unwrap();
    (s, again, cleaned, path)
}

#[test]
fn names_are_gone_and_every_number_is_the_same() {
    let mut looked_for = 0;
    for folder in ["bruker", "jcamp", "varian"].iter().flat_map(|f| samples(f)) {
        let (s, again, cleaned, path) = clean_copy(&folder);
        assert!(cleaned.remaining.is_empty(), "{folder:?}: {:?}", cleaned.remaining);
        let (old, new) = (s.app.state().unwrap(), again.app.state().unwrap());
        assert_eq!(old.all::<Spectrum>().count(), new.all::<Spectrum>().count());
        for (a, b) in old.all::<Spectrum>().zip(new.all::<Spectrum>()) {
            assert!(b.title.is_none() && a.axes == b.axes && a.kind == b.kind);
            assert_eq!(s.app.spectrum_data(&a.id).unwrap().1, again.app.spectrum_data(&b.id).unwrap().1, "{folder:?}");
        }
        let content = everything(&path, &again);
        assert!(names_in(&s).contains(&"Norpinguisone 7".to_owned()));
        for name in names_in(&s) {
            looked_for += 1;
            assert!(!content.contains(&name), "{folder:?} still says “{name}”");
        }
        let store = Store::open(&path).unwrap();
        assert!(store.lines("ai1", 0).unwrap().is_empty());
        // The project itself is untouched.
        assert_eq!(s.app.with_desk(|d| Ok(d.store().lines("ai1", 0)?.len())).unwrap(), 1);
        assert!(old.all::<SourceFiles>().all(|x| !x.name.starts_with("data ")));
    }
    assert!(looked_for > 10, "{looked_for}");
}

#[test]
fn formats_that_keep_their_names_are_named() {
    for (format, said) in
        [("jeol", "JEOL"), ("nmrpipe", "NMRPipe"), ("nmrml", "nmrML"), ("mzml", "mzML"), ("nmredata", "NMReDATA")]
    {
        let folder = samples(format).remove(0);
        let (_, _, cleaned, _) = clean_copy(&folder);
        assert!(cleaned.remaining.iter().any(|t| t.en.contains(said) && t.de.contains(said)), "{format}: {cleaned:?}");
    }
}

#[test]
fn the_solved_example_stays_a_solved_example() {
    let s = session();
    s.work_through();
    let path = s.folder.path().join("copy.ailsadesk");
    clean::save(&s.app, &path).unwrap();
    let again = session();
    again.app.open_project(&path).unwrap();
    let (old, new) = (s.app.state().unwrap(), again.app.state().unwrap());
    let rest = |state: &desk_core::state::State| {
        let kept = state.entities().filter(|e| !matches!(e.id().split().0, "s" | "src"));
        kept.cloned().collect::<Vec<_>>()
    };
    assert_eq!(rest(&old), rest(&new));
    assert!(!everything(&path, &again).contains("santa fe"), "the title of the spectrometer's operator");
    // Never onto the project itself.
    let named = s.folder.path().join("mine.ailsadesk");
    s.app.save_as(&named).unwrap();
    let before = std::fs::read(&named).unwrap();
    assert_eq!(clean::save(&s.app, &named).unwrap_err().code, "invalid");
    assert_eq!(std::fs::read(&named).unwrap(), before);
}
