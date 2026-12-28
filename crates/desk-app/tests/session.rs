//! The example of the evaluation by hand, worked through with commands as the interface sends them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

use desk_app::app::{App, Event, Places};
use desk_app::search::{CANDIDATES, Live, LiveState, StoredCandidates};
use desk_core::command::Command;
use desk_core::model::{Actor, EngineRun, Hybrid, Id, LinkKind, LinkStatus, RunState, SearchOutcome};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const CARBONS: [(f64, u8, Hybrid); 14] = [
    (199.95, 0, Hybrid::Sp2),
    (163.11, 0, Hybrid::Sp2),
    (142.80, 1, Hybrid::Sp2),
    (117.32, 0, Hybrid::Sp2),
    (107.20, 1, Hybrid::Sp2),
    (57.93, 0, Hybrid::Sp3),
    (47.54, 0, Hybrid::Sp3),
    (38.13, 1, Hybrid::Sp3),
    (30.73, 2, Hybrid::Sp3),
    (29.43, 2, Hybrid::Sp3),
    (28.54, 2, Hybrid::Sp3),
    (19.70, 3, Hybrid::Sp3),
    (17.83, 3, Hybrid::Sp3),
    (14.57, 3, Hybrid::Sp3),
];

struct Session {
    app: Arc<App>,
    events: Receiver<Event>,
    folder: tempfile::TempDir,
}

fn lsd() -> Option<PathBuf> {
    let found = std::env::var_os("AILSA_DESK_LSD").map(PathBuf::from).filter(|p| p.is_file());
    if found.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "AILSA_DESK_LSD does not name a program");
        eprintln!("skipped: AILSA_DESK_LSD is not set");
    }
    found
}

fn session(lsd: PathBuf) -> Session {
    let folder = tempfile::tempdir().unwrap();
    let (tell, events) = channel();
    let places = Places {
        data: folder.path().join("Daten"),
        scratch: folder.path().join("scratch"),
        lsd: Some(lsd),
        surge: None,
        chem: None,
        example: None,
    };
    Session { app: App::new(places, tell), events, folder }
}

impl Session {
    fn run(&self, command: Command) -> Id {
        let receipt = self.app.run(&Actor::Human, command, None).unwrap();
        receipt.created.first().cloned().unwrap_or_else(|| "none".into())
    }

    /// Waits until the search that follows has settled and returns its number of structures.
    fn settled(&self) -> (SearchOutcome, u32) {
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            if let Ok(Event::Live { live }) = self.events.recv_timeout(Duration::from_secs(10))
                && let LiveState::Done { outcome, structures, .. } = live.state
            {
                return (outcome, structures);
            }
        }
        panic!("no news from the search that follows");
    }

    fn atom(&self, element: &str, shift: Option<f64>, h: u8, hybrid: Hybrid) -> Id {
        self.run(Command::AtomsAdd {
            element: element.into(),
            shift,
            hydrogens: vec![h],
            hybrid: vec![hybrid],
            proton_shifts: vec![],
            peak: None,
        })
    }

    fn link(&self, kind: LinkKind, a: &Id, b: &Id) -> Id {
        self.run(Command::LinksAdd {
            kind,
            a: vec![a.clone()],
            b: vec![b.clone()],
            status: LinkStatus::Used,
            reach: None,
        })
    }
}

#[test]
fn the_number_of_structures_follows_each_step() {
    let Some(lsd) = lsd() else { return };
    let s = session(lsd);
    s.app.live.switch(&s.app, false);
    s.app.new_project().unwrap();
    let path = s.folder.path().join("Prüfung 1.ailsadesk");
    s.app.save_as(&path).unwrap();
    s.run(Command::SampleSet {
        formula: Some("C14H18O2".into()),
        charge: None,
        solvent: Some("CDCl3".into()),
        exact_mass: None,
    });
    let atoms: Vec<Id> = CARBONS.iter().map(|(shift, h, y)| s.atom("C", Some(*shift), *h, *y)).collect();
    let ketone = s.atom("O", None, 0, Hybrid::Sp2);
    s.atom("O", None, 0, Hybrid::Sp3);
    for (a, b) in [(3, 5), (9, 11), (11, 8), (8, 14)] {
        s.link(LinkKind::Cosy, &atoms[a - 1], &atoms[b - 1]);
    }
    let methyls = [(1, 12), (6, 12), (7, 12), (9, 12), (6, 13), (7, 13), (8, 13), (10, 13), (7, 14), (8, 14), (11, 14)];
    for (a, b) in methyls {
        s.link(LinkKind::Hmbc, &atoms[a - 1], &atoms[b - 1]);
    }

    s.app.live.switch(&s.app, true);
    assert_eq!(s.settled(), (SearchOutcome::Solutions, 45));
    s.run(Command::BondsAdd { a: atoms[0].clone(), b: ketone });
    assert_eq!(s.settled(), (SearchOutcome::Solutions, 10));
    // The number returns with the state it belongs to.
    s.app.change(|desk| desk.undo(&Actor::Human)).unwrap();
    assert_eq!(s.settled(), (SearchOutcome::Solutions, 45));
    s.app.change(|desk| desk.redo(&Actor::Human)).unwrap();
    assert_eq!(s.settled(), (SearchOutcome::Solutions, 10));

    // An explicit search is kept in the project.
    let run = s.run(Command::SearchStart { long_range: None });
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let state = s.app.state().unwrap();
        let entity = state.get::<EngineRun>(&run).unwrap();
        if entity.state == RunState::Done {
            assert_eq!((entity.outcome, entity.structures, entity.solutions), (SearchOutcome::Solutions, 10, 36));
            break;
        }
        assert!(Instant::now() < end, "the search does not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    let stored = s.app.with_desk(|desk| Ok(desk.store().artefact(run.as_str(), CANDIDATES)?.unwrap())).unwrap();
    let stored: StoredCandidates = serde_json::from_slice(&stored).unwrap();
    assert_eq!((stored.candidates.len(), stored.atoms.len()), (10, 16));

    // Opened again, everything is there; nothing of the scratch files is left.
    let before = s.app.state().unwrap();
    s.app.finish();
    s.app.open_project(&path).unwrap();
    assert_eq!(s.app.state().unwrap(), before);
    std::thread::sleep(Duration::from_millis(500));
    s.app.close();
    let left = std::fs::read_dir(s.folder.path().join("scratch")).map_or(0, Iterator::count);
    assert!(left <= 1, "{left} folders left behind");
}

/// Counts that cannot add up are no failed search: the app says what is wrong instead of asking for a higher limit.
#[test]
fn contradicting_counts_are_named_as_such() {
    let Some(lsd) = lsd() else { return };
    let s = session(lsd);
    s.app.new_project().unwrap();
    s.run(Command::SampleSet { formula: Some("CH4".into()), charge: None, solvent: None, exact_mass: None });
    s.atom("C", Some(-2.3), 2, Hybrid::Sp3);
    assert_eq!(s.settled(), (SearchOutcome::Refused, 0));
    let desk_app::rpc::Reply::Json(checks) = desk_app::rpc::handle(&s.app, "checks", serde_json::json!({})).unwrap()
    else {
        panic!("no list")
    };
    let said = checks.to_string();
    assert!(said.contains("contradict each other before anything is searched"), "{said}");
    assert!(!said.contains("did not run properly") && !said.contains("raise the limit"), "{said}");
}

/// A carbon whose signal nobody found must not turn the search into one for another compound.
#[test]
fn atoms_that_are_not_those_of_the_formula_are_not_searched() {
    let Some(lsd) = lsd() else { return };
    let s = session(lsd);
    s.app.new_project().unwrap();
    // Propan-1-ol without the carbon that carries the oxygen.
    s.run(Command::SampleSet { formula: Some("C3H8O".into()), charge: None, solvent: None, exact_mass: None });
    let unlike = || {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            assert!(Instant::now() < end, "still searched: {:?}", s.app.live.state());
            if let Some(Live { state: LiveState::Unlike { text }, .. }) = s.app.live.state() {
                return text;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    s.atom("C", Some(10.0), 3, Hybrid::Sp3);
    s.atom("C", Some(25.0), 2, Hybrid::Sp3);
    s.atom("O", None, 1, Hybrid::Sp3);
    std::thread::sleep(Duration::from_millis(400));
    let text = unlike();
    assert!(text.en.starts_with("The atoms have 1 C fewer than the formula"), "{}", text.en);
    assert!(s.app.live.now().is_none(), "a result of another formula");
    let refused = s.app.run(&Actor::Human, Command::SearchStart { long_range: None }, None).unwrap_err();
    assert_eq!((refused.code.as_str(), &refused.text), ("first", &text));
    // One too many of another element is named beside it.
    let sulfur = s.atom("S", None, 0, Hybrid::Sp3);
    std::thread::sleep(Duration::from_millis(400));
    assert!(unlike().en.starts_with("The atoms have 1 S more and 1 C fewer than"), "{}", unlike().en);
    s.run(Command::AtomsRemove { atoms: vec![sulfur] });
    // With the carbon nobody saw, without a shift, it is searched: propan-1-ol alone fits.
    while s.events.try_recv().is_ok() {}
    s.atom("C", None, 2, Hybrid::Sp3);
    assert_eq!(s.settled(), (SearchOutcome::Solutions, 1));
    // Another formula for the same atoms is another question.
    s.run(Command::SampleSet { formula: Some("C4H8O".into()), charge: None, solvent: None, exact_mass: None });
    std::thread::sleep(Duration::from_millis(400));
    assert!(unlike().en.contains("1 C fewer"));
}
