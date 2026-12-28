//! The user's file and the working copy: nothing confirmed is lost, nothing of others is overwritten.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_app::app::{App, Event, Places};
use desk_core::command::Command;
use desk_core::model::{Actor, Note};
use desk_core::store::Store;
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
