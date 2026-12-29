//! The database of known compounds: getting it, looking things up, and keeping it apart from elucidation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr, clippy::indexing_slicing)]

use desk_ai::Tools;
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::app::{App, Event, Places};
use desk_app::lookup::{Asked, LookupStatus, Offer, Stage, Work, asked_by_ai, search};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Entity, Hybrid, Id, Lookup};
use desk_net::What;
use desk_net::test_server::{Manner, Server};
use lookup::Signal;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// The small database of crates/lookup, with `filler` bytes that cannot be compressed.
fn database(path: &Path, filler: usize) {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../lookup/tests/data/compounds.tsv"))
            .unwrap();
    let mut made = Connection::open(path).unwrap();
    made.execute_batch(
        "CREATE TABLE compounds (id INTEGER PRIMARY KEY, name TEXT, smiles TEXT, formula TEXT, formula_normalized TEXT,
             inchi TEXT, inchi_key TEXT, carbon_count INTEGER, source TEXT);
         CREATE TABLE shifts (id INTEGER PRIMARY KEY, compound_id INTEGER, atom_index INTEGER, shift_ppm REAL,
             hydrogen_count INTEGER, sigma REAL, status TEXT, support INTEGER);
         CREATE TABLE schema_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE filler (bytes BLOB);",
    )
    .unwrap();
    let all = made.transaction().unwrap();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let id: i64 = f[0].parse().unwrap();
        let carbons: i64 = f[7].parse().unwrap();
        all.execute(
            "INSERT INTO compounds VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id, f[1], f[2], f[3], f[4], f[5], f[6], carbons, f[8]],
        )
        .unwrap();
        for shift in f[9].split_whitespace() {
            let s: Vec<&str> = shift.split(':').collect();
            let (atom, ppm): (i64, f64) = (s[0].parse().unwrap(), s[1].parse().unwrap());
            all.execute(
                "INSERT INTO shifts (compound_id, atom_index, shift_ppm, hydrogen_count, status)
                 VALUES (?1, ?2, ?3, ?4, 'ok')",
                params![id, atom, ppm, s[2].parse::<i64>().ok()],
            )
            .unwrap();
        }
    }
    all.execute("INSERT INTO filler VALUES (randomblob(?1))", [i64::try_from(filler).unwrap()]).unwrap();
    all.commit().unwrap();
}

struct Source {
    server: Server,
    offer: Offer,
    archive: Vec<u8>,
    folder: tempfile::TempDir,
}

fn source(filler: usize) -> Source {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("ailsa-derep.db");
    database(&path, filler);
    let content = std::fs::read(&path).unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("ailsa-derep.db", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(&content).unwrap();
    let archive = zip.finish().unwrap().into_inner();
    std::fs::write(folder.path().join("ailsa-derep.db.zip"), &archive).unwrap();
    let server = Server::new(archive.clone());
    let offer = Offer {
        url: server.url(),
        what: What { name: "small database, version 1".into(), size: archive.len() as u64, md5: md5(&archive) },
        doi: "10.0000/none".into(),
        host: "127.0.0.1".into(),
        unpacked: content.len() as u64,
        list: 100_000,
        piece: 40_000,
        reserve: 0,
        thrifty: false,
    };
    Source { server, offer, archive, folder }
}

/// By the class under test, from bytes whose arrival is compared elsewhere; `the_checksum_covers_every_byte` in desk-net
/// ties it to a published value.
fn md5(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

struct Desk {
    app: Arc<App>,
    events: Receiver<Event>,
}

/// An app with its files in `folder`; a second one in the same folder is the app after a restart.
fn desk(folder: &Path, offer: &Offer) -> Desk {
    let (tell, events) = channel();
    let places = Places {
        data: folder.join("Käthe's data"),
        scratch: folder.join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    let app = App::new(places, tell);
    app.lookup.offer_instead(offer.clone());
    Desk { app, events }
}

impl Desk {
    fn call(&self, method: &str, params: Value) -> Result<Value, Refusal> {
        handle(&self.app, method, params).map(|reply| match reply {
            Reply::Json(value) => value,
            Reply::Data(..) => panic!("unexpected bytes"),
        })
    }

    fn download(&self) -> LookupStatus {
        self.forget();
        self.call("lookup.download", json!({ "agreed": true })).unwrap();
        self.end()
    }

    fn use_file(&self, path: &Path) -> LookupStatus {
        self.forget();
        self.call("lookup.use_file", json!({ "path": path })).unwrap();
        self.end()
    }

    /// Old news must not be taken for new ones.
    fn forget(&self) {
        while self.events.try_recv().is_ok() {}
    }

    /// Waits until the work has ended.
    fn end(&self) -> LookupStatus {
        self.wait(|s| !matches!(s.stage, Stage::Working { .. }))
    }

    fn wait(&self, what: impl Fn(&LookupStatus) -> bool) -> LookupStatus {
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if let Ok(Event::Lookup { status }) = self.events.recv_timeout(Duration::from_secs(20))
                && what(&status)
            {
                return *status;
            }
        }
        panic!("no news")
    }

    fn folder(&self) -> PathBuf {
        self.app.places.data.join("reference")
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.folder())
            .map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect())
            .unwrap_or_default();
        names.sort_unstable();
        names
    }

    /// Bytes of the download on the disk.
    fn arrived(&self) -> u64 {
        let folder = std::fs::read_dir(self.folder().join("download"));
        let parts =
            folder.into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "part"));
        // Asked of the file itself: under Windows the folder learns the length of an open file late.
        parts.filter_map(|e| std::fs::metadata(e.path()).ok()).map(|m| m.len()).sum()
    }

    fn lookups(&self) -> Vec<Lookup> {
        self.app.state().unwrap().all::<Lookup>().cloned().collect()
    }

    fn entities_but_lookups(&self) -> Vec<Entity> {
        self.app
            .state()
            .unwrap()
            .entities()
            .filter(|e| !matches!(***e, Entity::Lookup(_)))
            .map(|e| (**e).clone())
            .collect()
    }
}

fn asked(formula: Option<&str>) -> Asked {
    // The invented ketone of the test data.
    let shifts = [214.5, 61.35, 48.2, 44.85, 40.1, 31.95, 26.4, 21.33, 17.8, 11.71];
    Asked {
        signals: shifts.iter().map(|s| Signal { shift: *s, hydrogens: None }).collect(),
        formula: formula.map(str::to_owned),
        tolerance: None,
        most: None,
    }
}

const READY: [&str; 4] = ["ailsa-derep.db", "in-use", "reference.json", "shifts.bin"];

#[test]
fn from_the_offer_to_an_answer() {
    let home = tempfile::tempdir().unwrap();
    let source = source(200_000);
    let d = desk(home.path(), &source.offer);

    let status = d.app.lookup.status();
    assert_eq!((status.stage, status.trouble), (Stage::Missing, None));
    assert_eq!(status.offer.download, source.archive.len() as u64);
    assert!(status.offer.free.unwrap() > status.offer.needed);
    assert_eq!(search(&d.app, &Actor::Human, &asked(None)).unwrap_err().code, "missing");
    // No agreement, no connection.
    assert_eq!(d.call("lookup.download", json!({ "agreed": false })).unwrap_err().code, "not_allowed");
    assert!(d.call("lookup.download", json!({})).is_err());
    assert!(source.server.requests().is_empty());

    d.call("lookup.download", json!({ "agreed": true })).unwrap();
    let works = RefCell::new(Vec::new());
    let status = d.wait(|s| match &s.stage {
        Stage::Working { work, done, total, .. } => {
            assert!(done <= total);
            if works.borrow().last() != Some(work) {
                works.borrow_mut().push(*work);
            }
            false
        }
        _ => true,
    });
    let Stage::Ready { contents, name, file } = status.stage else { panic!("{status:?}") };
    assert_eq!((contents.coconut, contents.nmrshiftdb), (296, 4));
    assert_eq!((name.as_str(), file), ("small database, version 1", None));
    assert_eq!(d.files(), READY);
    assert_eq!(works.into_inner()[..3], [Work::Downloading, Work::Checking, Work::Unpacking]);
    assert_eq!(source.server.requests().len(), 1);

    // Without a project there is nothing to note in.
    for formula in [Some("C10H16O"), None] {
        let answer = search(&d.app, &Actor::Human, &asked(formula)).unwrap();
        assert_eq!(answer.found.hits[1].name, "Invented ketone");
        assert!(!answer.noted);
    }
    assert_eq!(search(&d.app, &Actor::Human, &asked(Some("c6h6"))).unwrap_err().code, "invalid");
    // Without the chemistry service there are no drawings, but the search works.
    assert_eq!(d.call("lookup.drawings", json!({ "compounds": [900] })).unwrap()[0]["drawing"], Value::Null);

    // A new start finds everything, and a damaged list is made again.
    let again = desk(home.path(), &source.offer);
    assert!(matches!(again.app.lookup.status().stage, Stage::Ready { .. }));
    std::fs::write(again.folder().join("shifts.bin"), "x").unwrap();
    assert_eq!(search(&again.app, &Actor::Human, &asked(None)).unwrap().found.hits[1].name, "Invented ketone");

    again.call("lookup.remove", Value::Null).unwrap();
    assert!(!again.folder().exists());
    assert_eq!(again.app.lookup.status().stage, Stage::Missing);
}

#[test]
fn an_interrupted_download_goes_on_after_a_restart() {
    let home = tempfile::tempdir().unwrap();
    let source = source(300_000);
    let first = desk(home.path(), &source.offer);
    source.server.next([Manner::Break(100_000)]);
    source.server.always(Manner::Status(404, 0));
    let status = first.download();
    assert_eq!(status.stage, Stage::Begun { held: 100_000 });
    assert!(status.trouble.unwrap().en.contains("404"));

    // Paused by the user this time. The server falls silent in the middle, so that no computer is too fast or too slow.
    source.server.always(Manner::Fall(60_000));
    let second = desk(home.path(), &source.offer);
    assert_eq!(second.app.lookup.status().stage, Stage::Begun { held: 100_000 });
    second.call("lookup.download", json!({ "agreed": true })).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while second.arrived() < 160_000 {
        assert!(Instant::now() < end, "only {} bytes arrived", second.arrived());
        std::thread::sleep(Duration::from_millis(5));
    }
    // One download at a time, also from a second window.
    assert_eq!(second.call("lookup.download", json!({ "agreed": true })).unwrap_err().code, "not_allowed");
    let other = desk(home.path(), &source.offer);
    assert_eq!(other.call("lookup.download", json!({ "agreed": true })).unwrap_err().code, "not_allowed");
    // Opening a project does not disturb it.
    second.app.new_project().unwrap();
    assert!(matches!(second.app.lookup.status().stage, Stage::Working { work: Work::Downloading, .. }));
    second.call("lookup.pause", Value::Null).unwrap();
    let status = second.app.lookup.status();
    assert_eq!((status.stage, status.trouble), (Stage::Begun { held: 160_000 }, None));

    source.server.always(Manner::Good);
    let third = desk(home.path(), &source.offer);
    assert!(matches!(third.download().stage, Stage::Ready { .. }));
    let starts: Vec<u64> = source.server.ranges().iter().map(|r| r.0).collect();
    assert_eq!(starts, [0, 100_000, 100_000, 160_000]);
    assert_eq!(third.files(), READY);
}

#[test]
fn a_wrong_checksum_is_not_unpacked() {
    let home = tempfile::tempdir().unwrap();
    let source = source(200_000);
    let d = desk(home.path(), &source.offer);
    source.server.next([Manner::Wrong(150_000)]);
    let status = d.download();
    assert_eq!(status.stage, Stage::Missing);
    assert!(status.trouble.unwrap().en.contains("checksum"));
    assert_eq!(d.files(), ["in-use"]);
    // The next attempt starts from the beginning.
    assert!(matches!(d.download().stage, Stage::Ready { .. }));
    assert_eq!(d.app.lookup.status().trouble, None);
}

/// Whoever is told that it failed can try again in the same moment.
#[test]
fn trying_again_at_once_is_not_refused() {
    let home = tempfile::tempdir().unwrap();
    let source = source(0);
    let d = desk(home.path(), &source.offer);
    source.server.always(Manner::Status(404, 0));
    for n in 0..300 {
        let status = d.download();
        assert!(status.trouble.is_some_and(|t| t.en.contains("404")), "attempt {n}");
    }
    assert_eq!(source.server.requests().len(), 300);
}

#[test]
fn too_little_room_is_said_before_the_download() {
    let home = tempfile::tempdir().unwrap();
    let source = source(0);
    let d = desk(home.path(), &Offer { reserve: 1 << 60, ..source.offer.clone() });
    let refusal = d.call("lookup.download", json!({ "agreed": true })).unwrap_err();
    assert_eq!(refusal.code, "no_space");
    assert!(source.server.requests().is_empty());
}

#[test]
fn only_the_missing_pieces_are_fetched_again() {
    let home = tempfile::tempdir().unwrap();
    let source = source(1_000_000);
    let offer = Offer { thrifty: true, ..source.offer.clone() };
    let d = desk(home.path(), &offer);
    // As an interrupted unpacking with little room leaves it: the first pieces are gone, the others are there.
    let folder = d.folder().join("download");
    desk_net::Parts::open(&folder, &offer.what, offer.piece).unwrap();
    for (i, piece) in source.archive.chunks(40_000).enumerate().skip(7) {
        std::fs::write(folder.join(format!("{i:05}.part")), piece).unwrap();
    }
    std::fs::write(d.folder().join("ailsa-derep.new"), "half").unwrap();
    assert_eq!(d.app.lookup.status().stage, Stage::Begun { held: source.archive.len() as u64 - 280_000 });
    assert!(matches!(d.download().stage, Stage::Ready { .. }));
    assert_eq!(source.server.ranges(), [(0, 279_999)]);
    assert_eq!(d.files(), READY);
}

/// `AILSA_DESK_SMALL_DISK` names a folder on a file system of some 20 MB; see the workflow.
#[test]
fn archive_and_database_need_not_fit_together() {
    let Some(small) = std::env::var_os("AILSA_DESK_SMALL_DISK").map(PathBuf::from) else {
        eprintln!("skipped: AILSA_DESK_SMALL_DISK is not set");
        return;
    };
    let free = desk_net::free_space(&small).unwrap();
    assert!((15_000_000..100_000_000).contains(&free), "{free}");
    let home = tempfile::tempdir_in(&small).unwrap();
    let source = source(usize::try_from(free * 6 / 10).unwrap());
    assert!(source.offer.what.size + source.offer.unpacked > free);
    let d = desk(home.path(), &Offer { piece: 1_000_000, ..source.offer.clone() });
    let status = d.download();
    assert!(matches!(status.stage, Stage::Ready { .. }), "{status:?}");
    assert_eq!(search(&d.app, &Actor::Human, &asked(None)).unwrap().found.hits[1].name, "Invented ketone");
    d.call("lookup.remove", Value::Null).unwrap();

    // Somebody else fills the disk in the meantime.
    let d = desk(home.path(), &source.offer);
    d.forget();
    d.call("lookup.download", json!({ "agreed": true })).unwrap();
    let hog = small.join("hog");
    let mut file = std::fs::File::create(&hog).unwrap();
    while file.write_all(&[1; 100_000]).is_ok() {}
    let status = d.end();
    drop(file);
    std::fs::remove_file(&hog).unwrap();
    if !matches!(status.stage, Stage::Ready { .. }) {
        assert!(status.trouble.unwrap().en.contains("disk is full"));
        assert!(matches!(d.download().stage, Stage::Ready { .. }));
    }
    d.call("lookup.remove", Value::Null).unwrap();
}

#[test]
fn a_file_that_is_already_there_can_be_used() {
    let home = tempfile::tempdir().unwrap();
    let source = source(100_000);
    let own = source.folder.path().join("ailsa-derep.db");
    let d = desk(home.path(), &source.offer);
    let Stage::Ready { name, file, .. } = d.use_file(&own).stage else { panic!("not ready") };
    assert_eq!((name.as_str(), file.as_deref()), ("small database, version 1", own.to_str()));
    assert_eq!(d.files(), ["in-use", "reference.json", "shifts.bin"]);
    assert_eq!(search(&d.app, &Actor::Human, &asked(None)).unwrap().found.hits[1].name, "Invented ketone");
    // Removing means: the app forgets it.
    d.call("lookup.remove", Value::Null).unwrap();
    assert!(own.exists());

    let zip = source.folder.path().join("ailsa-derep.db.zip");
    assert!(matches!(d.use_file(&zip).stage, Stage::Ready { file: None, .. }));
    assert_eq!(d.files(), READY);
    d.call("lookup.remove", Value::Null).unwrap();

    let other = source.folder.path().join("letter.txt");
    std::fs::write(&other, "Dear all,").unwrap();
    assert_eq!(d.call("lookup.use_file", json!({ "path": other })).unwrap_err().code, "lookup");
    assert!(source.server.requests().is_empty());

    d.use_file(&own);
    std::fs::rename(&own, source.folder.path().join("moved.db")).unwrap();
    let status = d.app.lookup.status();
    assert_eq!(status.stage, Stage::Missing);
    assert!(status.trouble.unwrap().en.contains("no longer there"));
}

/// A project with a few carbon atoms, and the database beside it.
fn project() -> (tempfile::TempDir, Desk) {
    let home = tempfile::tempdir().unwrap();
    let source = source(0);
    let d = desk(home.path(), &source.offer);
    assert!(matches!(d.download().stage, Stage::Ready { .. }));
    d.app.live.switch(&d.app, false);
    d.app.new_project().unwrap();
    let run = |command| d.app.run(&Actor::Human, command, None).unwrap();
    run(Command::SampleSet { formula: Some("C10H16O".into()), charge: None, solvent: None, exact_mass: None });
    for (shift, h) in [(214.5, vec![0]), (61.35, vec![0, 1]), (48.2, vec![2])] {
        run(Command::AtomsAdd {
            element: "C".into(),
            shift: Some(shift),
            hydrogens: h,
            hybrid: vec![Hybrid::Sp3],
            proton_shifts: vec![],
            peak: None,
        });
    }
    (home, d)
}

#[test]
fn looking_up_changes_nothing_but_is_noted() {
    let (_home, d) = project();
    let suggestion = d.call("lookup.suggest", Value::Null).unwrap();
    assert_eq!(suggestion["formula"], "C10H16O");
    assert_eq!(
        suggestion["signals"],
        json!([
            { "shift": 214.5, "hydrogens": 0 }, { "shift": 61.35, "hydrogens": null }, { "shift": 48.2, "hydrogens": 2 }
        ])
    );

    let before = d.entities_but_lookups();
    let undo = |d: &Desk| d.call("snapshot", Value::Null).unwrap()["undo"].clone();
    let undoable = undo(&d);
    let answer = d.call("lookup.search", serde_json::to_value(asked(Some("C10H16O"))).unwrap()).unwrap();
    assert_eq!(answer["noted"], true);
    assert_eq!(d.entities_but_lookups(), before);
    assert_eq!(undo(&d), undoable, "undo must not take back that somebody looked");
    let noted = d.lookups();
    assert_eq!(noted.len(), 1);
    assert_eq!((noted[0].by.clone(), noted[0].allowed, noted[0].signals), (Actor::Human, true, 10));
    assert_eq!(noted[0].database, "small database, version 1");

    // Neither the entity nor the record tells what was found: an AI reads both.
    let record = serde_json::to_string(&(&noted, d.call("journal", json!({})).unwrap())).unwrap();
    for word in ["ketone", "CNP", "InChI"] {
        assert!(!record.contains(word), "{word}");
    }

    // The same search again is the same fact, another one is another.
    search(&d.app, &Actor::Human, &asked(Some("C10H16O"))).unwrap();
    assert_eq!(d.lookups().len(), 1);
    search(&d.app, &Actor::Human, &asked(None)).unwrap();
    assert_eq!(d.lookups().len(), 2);
}

#[test]
fn a_report_can_tell_what_came_first() {
    let (_home, d) = project();
    let declare = || {
        let command = Command::ConclusionDeclare {
            kind: desk_core::model::ConclusionKind::NotEnoughData,
            key: None,
            support: vec![],
            open: vec![],
            run: None,
        };
        d.app.run(&Actor::Human, command, None).unwrap().created[0].clone()
    };
    let first: Id = declare();
    search(&d.app, &Actor::Human, &asked(None)).unwrap();
    let looked = |conclusion: &Id| d.lookups().iter().any(|l| l.came_before(conclusion));
    assert!(!looked(&first));
    // A new conclusion was drawn by somebody who had looked.
    let second = declare();
    assert!(looked(&second));
    assert!(!looked(&first));
}

#[test]
fn an_ai_is_refused_and_the_attempt_is_recorded() {
    let (_home, d) = project();
    let before = d.entities_but_lookups();
    for (n, run) in ["ai1", "mcp:some client"].into_iter().enumerate() {
        let ai = Actor::Ai { run: run.into(), model: "any".into() };
        assert_eq!(search(&d.app, &ai, &asked(None)).unwrap_err().code, "not_allowed");
        assert_eq!(d.lookups().len(), n * 6 + 1);
        for tool in ["lookup.search", "lookup_status", "dereplicate-c13", "Search_COCONUT", "known_compounds"] {
            assert!(asked_by_ai(&d.app, &ai, tool).is_some(), "{tool}");
        }
        let last = d.lookups().pop().unwrap();
        assert!(!last.came_before(&Id::from("o1")));
        assert_eq!((last.by, last.allowed), (ai, false));
    }
    assert_eq!(d.lookups().len(), 12);
    assert_eq!(d.entities_but_lookups(), before);
    let steps = d.call("journal", json!({})).unwrap();
    let refused = steps.as_array().unwrap().iter().filter(|s| s["text"]["en"].as_str().unwrap().contains("refused"));
    assert_eq!(refused.count(), 12);
}

#[test]
fn the_tool_host_reports_attempts() {
    let (_home, d) = project();
    for (n, access) in [Access::Solve, Access::Review, Access::Visitor].into_iter().enumerate() {
        let ai = Actor::Ai { run: "ai1".into(), model: "any".into() };
        let tools = CaseTools::new(Arc::clone(&d.app), ai, access);
        for tool in tools.list() {
            let (name, text) = (tool.name.as_str(), tool.description.to_lowercase());
            assert!(!["known compound", "reference database", "coconut"].iter().any(|w| text.contains(w)), "{name}");
            assert!(tools.unknown(name).is_none(), "{name} sounds like looking up");
        }
        let answer = tools.unknown("lookup_search").unwrap();
        assert!(answer.text.contains("cannot be looked up"), "{}", answer.text);
        assert!(tools.unknown("weather").is_none());
        assert_eq!(d.lookups().len(), n + 1);
    }
}

#[test]
fn no_tool_of_an_ai_leads_to_the_database() {
    let (_home, d) = project();
    let ai = Actor::Ai { run: "ai1".into(), model: "any".into() };
    for (name, text, spec) in Command::ALL {
        assert!(asked_by_ai(&d.app, &ai, name).is_none(), "{name} sounds like looking up");
        if spec.ai {
            let text = text.to_lowercase();
            assert!(!["known compound", "reference database", "coconut"].iter().any(|w| text.contains(w)), "{name}");
        }
    }
    // Not under cover of the app either: the command that writes the note is closed to an AI.
    let record = Command::AppRecord { what: "lookup".into() };
    assert_eq!(d.app.run(&ai, record, Some("why".into())).unwrap_err().code, "not_allowed");
    assert!(d.lookups().is_empty());
}

/// Engines, model and AI must not be able to call the search: only the app itself depends on it.
#[test]
fn only_the_app_knows_the_search() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut users = Vec::new();
    for folder in std::fs::read_dir(crates).unwrap() {
        let folder = folder.unwrap();
        let Ok(manifest) = std::fs::read_to_string(folder.path().join("Cargo.toml")) else { continue };
        if manifest.lines().any(|l| l.trim_start().starts_with("lookup")) {
            users.push(folder.file_name().into_string().unwrap());
        }
    }
    assert_eq!(users, ["desk-app"]);
}
