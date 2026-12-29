//! Writing the person's file: whole or not at all, nothing of others lost, everything they gave the file kept.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_app::app::{App, Event, Places};
use desk_app::rpc::{Reply, handle};
use desk_app::workspace::Agreed;
use desk_core::command::Command;
use desk_core::model::{Actor, Note};
use desk_core::store::Store;
use serde_json::json;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime};

struct Desk {
    app: Arc<App>,
    _events: Receiver<Event>,
}

fn desk(data: &Path) -> Desk {
    let (tell, events) = channel();
    let places = Places {
        data: data.join("data"),
        scratch: data.join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    Desk { app: App::new(places, tell), _events: events }
}

impl Desk {
    fn note(&self, text: &str) {
        self.app.run(&Actor::Human, Command::NotesAdd { about: None, text: text.into() }, None).unwrap();
    }

    /// Something of a few megabytes, so that writing takes a while.
    fn import(&self) {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/example/example-1.zip");
        let paths = vec![example.to_string_lossy().into_owned()];
        self.app.run(&Actor::Human, Command::DataImport { paths }, None).unwrap();
    }

    fn ask(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, desk_core::exec::Refusal> {
        handle(&self.app, method, params).map(|reply| match reply {
            Reply::Json(value) => value,
            Reply::Data(..) => panic!("{method} answers with numbers"),
        })
    }

    fn problem(&self) -> desk_core::text::Text {
        self.app.saved().problem.expect("a problem")
    }
}

/// Texts of the notes in a project file.
fn notes(path: &Path) -> BTreeSet<String> {
    let desk = desk_core::desk::Desk::new(Store::look(path).unwrap(), Box::new(String::new)).unwrap();
    desk.state().all::<Note>().map(|n| n.text.clone()).collect()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Every project file in the folder, whatever it is called.
fn all_notes(folder: &Path) -> BTreeSet<String> {
    let files = names(folder).into_iter().filter(|n| n.ends_with(".ailsadesk") && !n.starts_with('.'));
    files.flat_map(|n| notes(&folder.join(n))).collect()
}

/// A project in `folder/case.ailsadesk`, and the version a colleague made of it.
fn shared(folder: &Path, data: &Path) -> (Desk, PathBuf, PathBuf) {
    let file = folder.join("case.ailsadesk");
    let mine = desk(data);
    mine.app.new_project().unwrap();
    mine.import();
    mine.app.save_as(&file).unwrap();
    let elsewhere = data.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let theirs = elsewhere.join("case.ailsadesk");
    std::fs::copy(&file, &theirs).unwrap();
    let colleague = desk(&elsewhere);
    colleague.app.open_project(&theirs).unwrap();
    colleague.note("work of a colleague");
    colleague.app.finish();
    (mine, file, theirs)
}

/// The version of somebody else comes while the app writes, not before: as soon as something new appears in the folder.
#[test]
fn a_version_that_comes_while_the_app_writes_is_kept() {
    let mut hits = 0;
    for round in 0..12 {
        let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mine, file, theirs) = shared(folder.path(), data.path());
        // On the same disk, so that putting it in place is one step, as a synchronisation does it.
        let ready = data.path().join("ready");
        std::fs::copy(&theirs, &ready).unwrap();
        mine.note("mine");
        let (stop, hit) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|s| {
            s.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    if names(folder.path()).len() > 1 {
                        std::thread::sleep(Duration::from_millis(round % 6));
                        hit.store(std::fs::rename(&ready, &file).is_ok(), Ordering::Relaxed);
                        return;
                    }
                }
            });
            mine.app.write_through();
            stop.store(true, Ordering::Relaxed);
        });
        if !hit.load(Ordering::Relaxed) {
            continue;
        }
        hits += 1;
        // It came during the writing or right after it. Either way the next saving notices it.
        mine.note("mine again");
        mine.app.finish();
        let there = all_notes(folder.path());
        assert!(there.contains("work of a colleague"), "round {round}: {:?} {there:?}", names(folder.path()));
        assert!(there.contains("mine") && there.contains("mine again"), "round {round}: {there:?}");
        assert!(names(folder.path()).iter().all(|n| !n.starts_with('.')), "{:?}", names(folder.path()));
    }
    assert!(hits > 0, "it never came while the app wrote, so this says nothing");
}

/// What a crash left in the person's folder goes with the next saving, and nothing that only looks similar.
#[test]
fn leftovers_of_a_crash_are_cleared_away() {
    let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = folder.path().join("case.ailsadesk");
    let first = desk(data.path());
    first.app.new_project().unwrap();
    first.note("one");
    first.app.save_as(&file).unwrap();
    first.app.finish();
    let own = [".case.ailsadesk.4711.tmp", ".case.ailsadesk.4711.tmp-journal"];
    let others = [
        ".case.ailsadesk.tmp",
        ".case.ailsadesk.4711x.tmp",
        ".other.ailsadesk.4711.tmp",
        "case.ailsadesk.4711.tmp",
        ".case.ailsadesk.4711.tmp.txt",
        ".case.ailsadesk.4712.tmp",
    ];
    for name in own.iter().chain(&others) {
        std::fs::write(folder.path().join(name), "x").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(3 * 3600);
        // The last one is new: another computer may be writing it at this moment.
        if !name.contains("4712") {
            std::fs::File::options()
                .write(true)
                .open(folder.path().join(name))
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
    }
    let second = desk(data.path());
    second.app.open_project(&file).unwrap();
    second.note("two");
    second.app.finish();
    let mut left: Vec<&str> = others.to_vec();
    left.push("case.ailsadesk");
    left.sort_unstable();
    assert_eq!(names(folder.path()), left);
}

/// The card beside the working copy, which says what the person's file holds.
fn card(data: &Path) -> PathBuf {
    let working = data.join("data/working");
    names(&working).iter().find(|n| n.ends_with(".json")).map(|n| working.join(n)).unwrap()
}

/// A crash between the exchange and the note about it: the file has everything, and the card does not know.
#[test]
fn a_copy_whose_steps_are_all_in_the_file_is_no_unsaved_work() {
    let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = folder.path().join("case.ailsadesk");
    let first = desk(data.path());
    first.app.new_project().unwrap();
    first.app.save_as(&file).unwrap();
    first.note("one");
    let before = std::fs::read(card(data.path())).unwrap();
    first.app.write_through();
    std::fs::write(card(data.path()), &before).unwrap();
    // Killed while the card or the complete copy was written.
    for unfinished in ["json.new", "whole", "whole-journal"] {
        std::fs::write(card(data.path()).with_extension(unfinished), "{").unwrap();
    }
    drop(first);
    let second = desk(data.path());
    let left = second.app.unsaved();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(names(&data.path().join("data/working")), Vec::<String>::new());

    second.app.open_project(&file).unwrap();
    second.note("two");
    let before = std::fs::read(card(data.path())).unwrap();
    second.app.write_through();
    let mut stale: serde_json::Value = serde_json::from_slice(&before).unwrap();
    // One step more reached only the copy: that is unsaved work, but nobody else has changed the file.
    second.note("three");
    stale["step"] = json!(3);
    std::fs::write(card(data.path()), stale.to_string()).unwrap();
    drop(second);
    let third = desk(data.path());
    let left = third.app.unsaved();
    assert_eq!(left.len(), 1);
    third.app.resume(Path::new(&left[0].path)).unwrap();
    third.app.finish();
    assert_eq!(names(folder.path()), ["case.ailsadesk"]);
    assert_eq!(notes(&file).len(), 3);
}

/// The same crash, and the version from before the exchange still lies beside the file. It is ours, whatever else the card
/// has to learn about the file at the same time.
#[test]
fn the_version_before_goes_although_the_copy_went_on() {
    let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = folder.path().join("case.ailsadesk");
    let first = desk(data.path());
    first.app.new_project().unwrap();
    first.note("one");
    first.app.save_as(&file).unwrap();
    let (before, old) = (std::fs::read(card(data.path())).unwrap(), data.path().join("old"));
    first.note("two");
    std::fs::rename(&file, &old).unwrap();
    std::fs::copy(&old, &file).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(std::fs::metadata(&old).unwrap().modified().unwrap())
        .unwrap();
    first.app.write_through();
    // One step reached the copy while the file was on its way.
    first.note("three");
    let part = folder.path().join(".case.ailsadesk.0123456789ab.part");
    let mut stale: serde_json::Value = serde_json::from_slice(&before).unwrap();
    stale["step"] = json!(3);
    stale["part"] = json!(part);
    std::fs::write(card(data.path()), stale.to_string()).unwrap();
    drop(first);
    std::fs::rename(&old, part.with_extension("old.part")).unwrap();
    let second = desk(data.path());
    // The start screen looks first, then somebody opens the file.
    assert_eq!(second.app.unsaved().len(), 1);
    second.app.open_project(&file).unwrap();
    second.app.finish();
    assert_eq!(names(folder.path()), ["case.ailsadesk"]);
    assert_eq!(notes(&file).len(), 3);
}

/// Somebody else's version came; the sentence about it stays until somebody has put it aside.
#[test]
fn the_news_of_a_second_version_outlives_the_next_saving() {
    let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mine, file, theirs) = shared(folder.path(), data.path());
    std::fs::copy(&theirs, &file).unwrap();
    mine.note("mine");
    mine.app.write_through();
    let told = mine.problem();
    assert!(told.en.contains("changed by another program"), "{told:?}");
    mine.note("more");
    mine.app.write_through();
    assert_eq!(mine.problem(), told);
    assert!(mine.app.saved().up_to_date);
    // A name of its own settles the matter.
    mine.app.save_as(&folder.path().join("own")).unwrap();
    assert_eq!(mine.app.saved().problem, None);
}

/// The last moment of an exchange in two steps, as on Windows: the old file has another name, the new one is not there yet.
#[test]
fn a_crash_between_two_files_leaves_a_way_back() {
    let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = folder.path().join("case.ailsadesk");
    let first = desk(data.path());
    first.app.new_project().unwrap();
    first.note("one");
    first.app.save_as(&file).unwrap();
    drop(first);
    std::fs::remove_file(&file).unwrap();
    let second = desk(data.path());
    let left = second.app.unsaved();
    assert_eq!(left.len(), 1);
    second.app.resume(Path::new(&left[0].path)).unwrap();
    second.app.finish();
    assert!(notes(&file).contains("one"));
    assert!(second.app.unsaved().is_empty());
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().mode() & 0o777
    }

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Protection against writing does not bind root, so such a test says nothing there.
    fn is_root(folder: &Path) -> bool {
        let probe = folder.join("probe");
        std::fs::write(&probe, "").unwrap();
        chmod(&probe, 0o444);
        let writable = std::fs::File::options().write(true).open(&probe).is_ok();
        std::fs::remove_file(&probe).unwrap();
        writable
    }

    #[test]
    fn a_protected_file_is_not_written() {
        let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        if is_root(folder.path()) {
            return;
        }
        let file = folder.path().join("case.ailsadesk");
        let mine = desk(data.path());
        mine.app.new_project().unwrap();
        mine.note("one");
        mine.app.save_as(&file).unwrap();
        chmod(&file, 0o444);
        mine.note("two");
        mine.app.write_through();
        assert_eq!(notes(&file).len(), 1);
        assert_eq!(mode(&file), 0o444);
        assert!(!mine.app.saved().up_to_date);
        assert!(mine.problem().en.contains("write-protected") && mine.problem().de.contains("schreibgeschützt"));
        // Nothing is lost by closing it.
        mine.app.finish();
        let left = mine.app.unsaved();
        assert_eq!(left.len(), 1);

        // Somebody who says so gets the file replaced, as often as they work on it, and it stays protected.
        mine.app.resume(Path::new(&left[0].path)).unwrap();
        let saved = mine.ask("project.save", json!({ "protected": true })).unwrap();
        assert_eq!(
            (&saved["up_to_date"], &saved["protected"], &saved["problem"]),
            (&json!(true), &json!(false), &json!(null))
        );
        mine.note("three");
        mine.app.finish();
        assert_eq!(notes(&file).len(), 3);
        assert_eq!(mode(&file), 0o444);

        // Opened while it is protected, it is an ordinary project and not a damaged one.
        mine.app.open_project(&file).unwrap();
        assert_eq!(mine.app.mended(), None);
        mine.note("four");
        assert_eq!(mine.app.save_as(&file).unwrap_err().code, "protected");
        mine.app.write_over_protection();
        assert_eq!((notes(&file).len(), mode(&file)), (4, 0o444));
        mine.app.finish();

        // Another project does not get there by the usual question whether a file may be replaced.
        let other = desk(&data.path().join("other"));
        other.app.new_project().unwrap();
        other.note("other");
        let save = |agreed: serde_json::Value| {
            let mut params = agreed;
            params["path"] = json!(file);
            other.ask("project.save_as", params).map_err(|e| e.code)
        };
        assert_eq!(save(json!({})), Err("exists".to_owned()));
        assert_eq!(save(json!({ "replace": true })), Err("protected".to_owned()));
        assert_eq!(notes(&file).len(), 4);
        save(json!({ "replace": true, "protected": true })).unwrap();
        assert_eq!((notes(&file).len(), mode(&file)), (1, 0o444));
    }

    /// A refusal leaves nothing behind, not even the copy a file of an older format gets before it is replaced.
    #[test]
    fn a_protected_file_of_an_older_format_gets_no_copy() {
        let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        if is_root(folder.path()) {
            return;
        }
        let file = folder.path().join("old.ailsadesk");
        let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("../desk-core/tests/data/format-1.ailsadesk");
        std::fs::write(&file, std::fs::read(old).unwrap()).unwrap();
        chmod(&file, 0o444);
        let mine = desk(data.path());
        mine.app.open_project(&file).unwrap();
        mine.note("new");
        mine.app.write_through();
        assert_eq!(mine.app.save_as(&file).unwrap_err().code, "protected");
        assert_eq!(names(folder.path()), ["old.ailsadesk"]);
        mine.app.write_over_protection();
        assert_eq!(names(folder.path()), ["old (format 1).ailsadesk", "old.ailsadesk"]);
        assert!(mine.problem().en.contains("older version") && mine.app.saved().up_to_date);
    }

    /// Labels, the date of creation, and a link whose target does not exist yet.
    #[test]
    fn what_the_person_gave_the_file_stays() {
        let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = folder.path().join("case.ailsadesk");
        let link = data.path().join("link.ailsadesk");
        symlink(&file, &link).unwrap();
        let mine = desk(data.path());
        mine.app.new_project().unwrap();
        mine.app.save_as(&link).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink() && file.is_file());
        let label = "user.ailsa-desk.test";
        // Some file systems of Linux have no labels.
        let labelled = rustix::fs::setxattr(&file, label, b"red", rustix::fs::XattrFlags::empty()).is_ok();
        assert!(labelled || cfg!(target_os = "linux"));
        chmod(&file, 0o640);
        let created = std::fs::metadata(&file).unwrap().created().ok();
        std::thread::sleep(Duration::from_millis(20));
        mine.note("one");
        mine.app.write_through();
        assert_eq!(notes(&file).len(), 1);
        assert_eq!(mode(&file), 0o640);
        if labelled {
            let mut value = [0u8; 16];
            let n = rustix::fs::getxattr(&file, label, &mut value).unwrap();
            assert_eq!(&value[..n], b"red");
        }
        if cfg!(target_os = "macos") {
            assert_eq!(std::fs::metadata(&file).unwrap().created().ok(), created);
        }
    }

    #[test]
    fn rights_and_links_stay() {
        let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = folder.path().join("case.ailsadesk");
        let mine = desk(data.path());
        mine.app.new_project().unwrap();
        mine.note("one");
        mine.app.save_as(&file).unwrap();
        mine.app.finish();
        std::fs::create_dir(folder.path().join("desktop")).unwrap();
        let link = folder.path().join("desktop/my case.ailsadesk");
        symlink("../case.ailsadesk", &link).unwrap();
        for wanted in [0o600, 0o640, 0o664] {
            chmod(&file, wanted);
            mine.app.open_project(&link).unwrap();
            mine.note(&format!("{wanted:o}"));
            mine.app.finish();
            assert_eq!(mode(&file), wanted, "{wanted:o}");
            assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
            assert!(notes(&file).contains(&format!("{wanted:o}")));
        }
        assert_eq!(names(&folder.path().join("desktop")), ["my case.ailsadesk"]);
        assert_eq!(mine.app.recent()[0].name, "my case.ailsadesk", "it is called as the person called it");
    }

    #[test]
    fn a_problem_is_told_in_one_language_and_without_inner_paths() {
        let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        if is_root(folder.path()) {
            return;
        }
        let place = folder.path().join("closed");
        std::fs::create_dir(&place).unwrap();
        let file = place.join("case.ailsadesk");
        let mine = desk(data.path());
        mine.app.new_project().unwrap();
        mine.note("one");
        mine.app.save_as(&file).unwrap();
        mine.note("two");
        chmod(&place, 0o555);
        mine.app.write_through();
        let told = mine.problem();
        let refused = mine.app.save_as(&place.join("another.ailsadesk")).unwrap_err().text;
        chmod(&place, 0o755);
        for text in [told, refused] {
            for word in ["unable", "denied", "os error", ".tmp", "database", "/"] {
                assert!(!text.de.contains(word) && !text.en.contains(word), "{word}: {text:?}");
            }
            // What can be done about it.
            assert!(text.de.contains("Sichern als") && text.en.contains("Save as"), "{text:?}");
        }
    }
}

/// The dialog of the system asked about `Report`; that the app adds an ending nobody was told.
#[test]
fn a_name_without_ending_does_not_replace_a_file() {
    let (folder, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let theirs = folder.path().join("Report.ailsadesk");
    let other = desk(&data.path().join("other"));
    other.app.new_project().unwrap();
    other.note("somebody's work");
    other.app.save_as(&theirs).unwrap();
    other.app.finish();
    let mine = desk(&data.path().join("mine"));
    mine.app.new_project().unwrap();
    mine.note("mine");
    let refusal = mine.app.save_as(&folder.path().join("Report")).unwrap_err();
    assert_eq!(refusal.code, "exists");
    assert!(refusal.text.en.contains("Report.ailsadesk") && refusal.text.de.contains("Report.ailsadesk"));
    assert_eq!(mine.app.save_copy(&folder.path().join("Report")).unwrap_err().code, "exists");
    assert_eq!(names(folder.path()), ["Report.ailsadesk"]);
    assert!(notes(&theirs).contains("somebody's work"));
    assert!(mine.app.saved().name.is_none());
    // Whoever agrees gets it, and what the dialog of the system has asked needs no second question.
    mine.app.save_copy_agreed(&folder.path().join("Report"), Agreed { replace: true, protected: false }).unwrap();
    assert!(notes(&theirs).contains("mine"));
    // The own file is no question.
    mine.app.save_as(&folder.path().join("own")).unwrap();
    mine.app.save_as(&folder.path().join("own.ailsadesk")).unwrap();
    std::fs::remove_file(folder.path().join("own.ailsadesk")).unwrap();
    // A name with dots is not cut.
    mine.app.save_as(&folder.path().join("Fraction 3.2")).unwrap();
    assert_eq!(names(folder.path()), ["Fraction 3.2.ailsadesk", "Report.ailsadesk"]);
}
