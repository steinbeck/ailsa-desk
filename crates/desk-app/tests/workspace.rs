//! The user's file and the working copy: nothing confirmed is lost, nothing of others is overwritten.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_app::app::{App, Event, Places};
use desk_core::command::Command;
use desk_core::model::{Actor, Note};
use desk_core::store::{FORMAT, Store};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

fn app(data: &Path) -> (Arc<App>, Receiver<Event>) {
    let (tell, events) = channel();
    let places = Places {
        data: data.join("data"),
        scratch: data.join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    (App::new(places, tell), events)
}

fn note(app: &Arc<App>, text: &str) {
    app.run(&Actor::Human, Command::NotesAdd { about: None, text: text.into() }, None).unwrap();
}

fn notes(path: &Path) -> usize {
    Store::open(path).unwrap().load().unwrap().entries.len()
}

fn conflicts(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().contains("(conflict"))
        .collect()
}

#[test]
fn steps_after_the_last_save_survive_a_crash() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("Prüfung mit Leerzeichen.ailsadesk");
    let (first, _events) = app(folder.path());
    first.new_project().unwrap();
    first.save_as(&file).unwrap();
    note(&first, "one");
    first.write_through();
    note(&first, "two");
    assert_eq!(notes(&file), 1, "the user's file follows later");
    // The process is gone without a word: nothing is finished, and the system takes its locks away.
    drop(first);

    let (second, _events) = app(folder.path());
    assert_eq!(second.unsaved().len(), 1);
    second.open_project(&file).unwrap();
    assert_eq!(second.state().unwrap().all::<Note>().count(), 2);
    second.finish();
    assert_eq!(notes(&file), 2);
    assert!(second.unsaved().is_empty(), "nothing is left behind");
}

#[test]
fn a_change_from_elsewhere_is_never_overwritten() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("shared.ailsadesk");
    let (mine, _events) = app(folder.path());
    mine.new_project().unwrap();
    mine.save_as(&file).unwrap();
    note(&mine, "mine");
    mine.write_through();

    // The synchronisation brings another version of the file.
    let elsewhere = tempfile::tempdir().unwrap();
    let (other, _others) = app(elsewhere.path());
    let copy = elsewhere.path().join("shared.ailsadesk");
    std::fs::copy(&file, &copy).unwrap();
    other.open_project(&copy).unwrap();
    note(&other, "theirs 1");
    note(&other, "theirs 2");
    other.finish();
    std::fs::copy(&copy, &file).unwrap();

    note(&mine, "mine again");
    mine.write_through();
    assert_eq!(notes(&file), 3, "the other version stays as it is");
    let kept = conflicts(folder.path());
    assert_eq!(kept.len(), 1);
    assert_eq!(notes(&kept[0]), 2);
    assert!(mine.saved().problem.unwrap().en.contains("another"));
    // From now on the project is the new file.
    note(&mine, "and again");
    mine.finish();
    assert_eq!(notes(&kept[0]), 3);
    assert_eq!(conflicts(folder.path()).len(), 1);
}

#[test]
fn a_place_that_cannot_be_written_costs_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let away = folder.path().join("stick");
    std::fs::create_dir(&away).unwrap();
    let file = away.join("a.ailsadesk");
    let (app, _events) = app(folder.path());
    app.new_project().unwrap();
    app.save_as(&file).unwrap();
    note(&app, "one");
    std::fs::rename(&away, folder.path().join("unplugged")).unwrap();
    app.write_through();
    let saved = app.saved();
    assert!(!saved.up_to_date && saved.problem.is_some());
    note(&app, "two");
    std::fs::rename(folder.path().join("unplugged"), &away).unwrap();
    app.write_through();
    assert!(app.saved().up_to_date && app.saved().problem.is_none());
    assert_eq!(notes(&file), 2);
}

#[test]
fn a_project_without_a_name_is_offered_again() {
    let folder = tempfile::tempdir().unwrap();
    let (first, _events) = app(folder.path());
    first.new_project().unwrap();
    note(&first, "never saved");
    first.finish();
    let (second, _events) = app(folder.path());
    let left = second.unsaved();
    assert_eq!(left.len(), 1);
    second.resume(Path::new(&left[0].path)).unwrap();
    assert_eq!(second.state().unwrap().all::<Note>().count(), 1);
    // An empty one leaves nothing.
    second.save_as(&folder.path().join("now named")).unwrap();
    second.new_project().unwrap();
    second.finish();
    assert!(second.unsaved().is_empty());
    assert!(folder.path().join("now named.ailsadesk").is_file());
    assert_eq!(second.recent().len(), 1);
}

/// A project as the app of an earlier format wrote it.
fn old_project() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../desk-core/tests/data/format-1.ailsadesk")).unwrap()
}

fn files(folder: &Path) -> Vec<String> {
    let list = std::fs::read_dir(folder).unwrap().flatten().filter(|e| e.path().is_file());
    let mut names: Vec<String> = list.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn an_older_file_is_kept_when_the_new_format_takes_its_place() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("Altes Projekt.ailsadesk");
    std::fs::write(&file, old_project()).unwrap();
    let (app, _events) = app(folder.path());
    app.open_project(&file).unwrap();
    let steps = notes_in(&app);
    // Looking is no reason to touch the file.
    app.write_through();
    app.finish();
    assert!(std::fs::read(&file).unwrap() == old_project());

    app.open_project(&file).unwrap();
    note(&app, "new");
    app.write_through();
    assert_eq!(files(folder.path()), ["Altes Projekt (format 1).ailsadesk", "Altes Projekt.ailsadesk"]);
    assert!(std::fs::read(folder.path().join("Altes Projekt (format 1).ailsadesk")).unwrap() == old_project());
    assert_eq!(Store::open(&file).unwrap().format(), FORMAT);
    let said = app.saved().problem.unwrap();
    assert!(said.en.contains("Altes Projekt (format 1)") && said.de.contains("alte Datei"), "{said:?}");
    // Once is enough.
    note(&app, "newer");
    app.finish();
    assert_eq!(files(folder.path()).len(), 2);
    app.open_project(&file).unwrap();
    assert_eq!(notes_in(&app), steps + 2);
}

fn notes_in(app: &Arc<App>) -> usize {
    app.state().unwrap().all::<Note>().count()
}

#[test]
fn without_a_backup_the_older_file_stays_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("old.ailsadesk");
    std::fs::write(&file, old_project()).unwrap();
    // No name for a copy is free.
    std::fs::create_dir(folder.path().join("old (format 1).ailsadesk")).unwrap();
    for n in 1..1000 {
        std::fs::write(folder.path().join(format!("old (format 1 {n}).ailsadesk")), "").unwrap();
    }
    let (app, _events) = app(folder.path());
    app.open_project(&file).unwrap();
    note(&app, "new");
    app.write_through();
    assert!(std::fs::read(&file).unwrap() == old_project());
    assert!(!app.saved().up_to_date && app.saved().problem.is_some());
}

#[test]
fn unsaved_steps_of_an_older_app_are_taken_up_again() {
    let folder = tempfile::tempdir().unwrap();
    let working = folder.path().join("data/working");
    std::fs::create_dir_all(&working).unwrap();
    // The app was updated while a project without a name lay in its folder.
    std::fs::write(working.join("20260101-120000-0000.ailsadesk"), old_project()).unwrap();
    let (app, _events) = app(folder.path());
    let left = app.unsaved();
    assert_eq!(left.len(), 1);
    app.resume(Path::new(&left[0].path)).unwrap();
    note(&app, "goes on");
    app.save_as(&folder.path().join("now")).unwrap();
    assert_eq!(files(folder.path()), ["now.ailsadesk"], "there is no older file of the user to keep");
}

#[test]
fn a_damaged_file_is_put_together_again_and_stays_untouched() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("damaged.ailsadesk");
    let mut bytes = old_project();
    // Neither the head of the file nor its schema can be read any more.
    bytes[..4096].fill(0xa5);
    std::fs::write(&file, &bytes).unwrap();
    let (first, _events) = app(folder.path());
    first.open_project(&file).unwrap();
    let said = first.mended().unwrap();
    assert!(said.en.contains("damaged") && said.de.contains("beschädigt"), "{said:?}");
    assert!(first.saved().name.is_none(), "it needs a name of its own");
    assert!(notes_in(&first) > 0);
    note(&first, "work goes on");
    first.write_through();
    assert!(std::fs::read(&file).unwrap() == bytes);
    // It is not lost if the app ends before it has a name, and still says where it came from.
    drop(first);
    let (second, _events) = app(folder.path());
    // A search in the background may hold on to the first app for a moment longer than a process would.
    let ended = std::time::Instant::now();
    while second.unsaved().is_empty() && ended.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = second.unsaved();
    assert_eq!(left.len(), 1);
    second.resume(Path::new(&left[0].path)).unwrap();
    assert_eq!(second.mended(), Some(said));
    second.save_as(&folder.path().join("mended")).unwrap();
    assert_eq!(second.mended(), None);
    assert!(std::fs::read(&file).unwrap() == bytes);
}

#[test]
fn a_damaged_working_copy_is_put_together_again_and_kept() {
    let folder = tempfile::tempdir().unwrap();
    let (first, _events) = app(folder.path());
    first.new_project().unwrap();
    for n in 0..5 {
        note(&first, &format!("note {n}"));
    }
    drop(first);
    let (second, _events) = app(folder.path());
    let copy = PathBuf::from(&second.unsaved()[0].path);
    let db = rusqlite::Connection::open(&copy).unwrap();
    db.execute("UPDATE journal SET entry = replace(entry, 'note 3', 'nota 3') WHERE step = 4", []).unwrap();
    drop(db);
    second.resume(&copy).unwrap();
    assert_eq!(notes_in(&second), 4);
    assert!(second.mended().unwrap().en.contains("step 4"));
    assert!(copy.with_extension("damaged").is_file(), "there is no other copy of it");
    second.finish();
    assert_eq!(second.unsaved().len(), 1, "only the new one is offered");
}

#[test]
fn what_cannot_be_opened_leaves_the_open_project_alone() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _events) = app(folder.path());
    app.new_project().unwrap();
    note(&app, "mine");
    let picture = folder.path().join("picture.ailsadesk");
    std::fs::write(&picture, vec![7u8; 50_000]).unwrap();
    let newer = folder.path().join("newer.ailsadesk");
    drop(Store::create(&newer).unwrap());
    rusqlite::Connection::open(&newer).unwrap().execute_batch("PRAGMA user_version = 99").unwrap();
    for (file, word) in [(&picture, "not an Ailsa-Desk project"), (&newer, "newer version")] {
        let refusal = app.open_project(file).unwrap_err();
        assert!(refusal.text.en.contains(word), "{refusal}");
        assert_eq!(notes_in(&app), 1);
    }
    app.finish();
    assert_eq!(app.unsaved().len(), 1, "no copies of the others are left behind");
}

#[test]
fn opening_the_open_project_again_loses_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.ailsadesk");
    let (app, _events) = app(folder.path());
    app.new_project().unwrap();
    app.save_as(&file).unwrap();
    note(&app, "not yet in the file");
    app.open_project(&file).unwrap();
    assert_eq!(notes_in(&app), 1);
    assert!(conflicts(folder.path()).is_empty());
}
