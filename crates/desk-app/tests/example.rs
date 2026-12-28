//! From the raw folder to the right structure with nothing but the app's own proposals and the few decisions a person
//! makes, on the example that comes with the app.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

use case_engine::graph::{Node, Structure};
use desk_app::app::{App, Event, Places};
use desk_app::search::{CANDIDATES, StoredCandidates};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{
    Actor, Atom, EngineRun, Id, Link, LinkKind, LinkStatus, Peak, PeakRole, RunState, SearchOutcome, Spectrum,
    SpectrumKind,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// 13C shift, hydrogens, proton shifts: from the evaluation by hand.
const ATOMS: [(f64, u8, &[f64]); 14] = [
    (199.95, 0, &[]),
    (163.11, 0, &[]),
    (142.80, 1, &[7.312]),
    (117.32, 0, &[]),
    (107.20, 1, &[6.639]),
    (57.93, 0, &[]),
    (47.54, 0, &[]),
    (38.13, 1, &[1.83]),
    (30.73, 2, &[2.66, 1.447]),
    (29.43, 2, &[2.854, 2.658]),
    (28.54, 2, &[1.76, 1.21]),
    (19.70, 3, &[1.08]),
    (17.83, 3, &[0.93]),
    (14.57, 3, &[0.856]),
];

struct Session {
    app: Arc<App>,
    _events: Receiver<Event>,
    _folder: tempfile::TempDir,
}

fn session() -> Session {
    let folder = tempfile::tempdir().unwrap();
    let (tell, events) = channel();
    let places = Places {
        data: folder.path().join("data"),
        scratch: folder.path().join("scratch"),
        lsd: std::env::var_os("AILSA_DESK_LSD").map(PathBuf::from).filter(|p| p.is_file()),
        surge: None,
        chem: None,
        example: None,
    };
    let app = App::new(places, tell);
    app.live.switch(&app, false);
    app.new_project().unwrap();
    Session { app, _events: events, _folder: folder }
}

impl Session {
    fn run(&self, command: Command) -> Result<Vec<Id>, Refusal> {
        self.app.run(&Actor::Human, command, None).map(|r| r.created)
    }

    fn spectrum(&self, kind: SpectrumKind) -> Spectrum {
        self.app.state().unwrap().all::<Spectrum>().find(|s| s.kind == kind).cloned().unwrap()
    }

    fn atom(&self, shift: f64) -> Atom {
        let state = self.app.state().unwrap();
        state.all::<Atom>().find(|a| a.shift.is_some_and(|s| (s - shift).abs() < 0.06)).cloned().unwrap()
    }

    fn import(&self) {
        let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/example/example-1.zip");
        self.run(Command::DataImport { paths: vec![example.to_string_lossy().into_owned()] }).unwrap();
    }

    fn found(&self, run: &EngineRun) -> Vec<String> {
        let bytes =
            self.app.with_desk(|desk| Ok(desk.store().artefact(run.id.as_str(), CANDIDATES)?)).unwrap().unwrap();
        let stored: StoredCandidates = serde_json::from_slice(&bytes).unwrap();
        stored.candidates.into_iter().map(|c| c.identity).collect()
    }

    fn search(&self) -> EngineRun {
        let run = self.run(Command::SearchStart {}).unwrap().remove(0);
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let entity = self.app.state().unwrap().get::<EngineRun>(&run).cloned().unwrap();
            if entity.state == RunState::Done {
                return entity;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

/// The constitution published with the data, in the numbering of the carbons by falling shift, then the oxygens.
fn the_answer() -> String {
    const BONDS: [(usize, usize, u8); 18] = [
        (1, 15, 2),
        (1, 4, 1),
        (1, 6, 1),
        (2, 16, 1),
        (2, 4, 2),
        (2, 10, 1),
        (3, 16, 1),
        (3, 5, 2),
        (4, 5, 1),
        (6, 12, 1),
        (6, 9, 1),
        (6, 7, 1),
        (7, 13, 1),
        (7, 10, 1),
        (7, 8, 1),
        (8, 14, 1),
        (8, 11, 1),
        (9, 11, 1),
    ];
    let carbon = |h: u8| Node { element: "C".into(), hydrogens: h, charge: 0 };
    let oxygen = Node { element: "O".into(), hydrogens: 0, charge: 0 };
    let nodes = ATOMS.iter().map(|a| carbon(a.1)).chain([oxygen.clone(), oxygen]).collect();
    Structure::new(nodes, BONDS.iter().map(|(a, b, o)| (a - 1, b - 1, *o)), true).identity()
}

/// What a person does before asking for atoms: formula, and saying which lines are not the substance.
fn prepare(s: &Session) {
    s.import();
    s.run(Command::SampleSet { formula: Some("C14H18O2".into()), charge: None, solvent: None, exact_mass: None })
        .unwrap();
    let carbon = s.spectrum(SpectrumKind::Carbon);
    s.run(Command::PeaksPick { spectrum: carbon.id.clone(), min_snr: 8.0, region: None }).unwrap();
    let state = s.app.state().unwrap();
    let foreign: Vec<Id> = state
        .all::<Peak>()
        .filter(|p| p.spectrum == carbon.id && p.role == PeakRole::Signal)
        .filter(|p| ATOMS.iter().all(|a| (a.0 - p.at[0]).abs() > 0.06))
        .map(|p| p.id.clone())
        .collect();
    eprintln!("signals that are not the substance: {}", foreign.len());
    if !foreign.is_empty() {
        s.run(Command::PeaksSetRole { peaks: foreign, role: PeakRole::Impurity }).unwrap();
    }
}

#[test]
fn six_spectra_are_recognised_and_stay_readable_without_the_folder() {
    let s = session();
    s.import();
    let state = s.app.state().unwrap();
    let kinds: Vec<SpectrumKind> = state.all::<Spectrum>().map(|x| x.kind).collect();
    use SpectrumKind::{Carbon, Cosy, Dept135, Hmbc, Hsqc, Proton};
    assert_eq!(kinds, [Proton, Carbon, Dept135, Cosy, Hsqc, Hmbc]);
    for spectrum in state.all::<Spectrum>() {
        for version in &spectrum.versions {
            if version.recipe.is_none() {
                s.app.read_version(spectrum, &version.part).unwrap();
            }
        }
        let (head, bytes) = s.app.spectrum_data(&spectrum.id).unwrap();
        assert!(bytes.len() > 1000 && head["noise"].as_f64().unwrap() > 0.0);
    }
    assert_eq!(state.sample().solvent.as_deref(), Some("CDCl3"));
}

#[test]
fn the_proposed_atoms_are_those_found_by_hand() {
    let s = session();
    prepare(&s);
    s.run(Command::AtomsPropose {}).unwrap();
    for (shift, h, protons) in ATOMS {
        let atom = s.atom(shift);
        assert_eq!(atom.hydrogens.decided(), Some(h), "{shift}: {:?}", atom.hydrogens);
        assert_eq!(atom.proton_shifts.len(), protons.len(), "{shift}: {:?}", atom.proton_shifts);
        for (seen, wanted) in atom.proton_shifts.iter().zip(protons) {
            assert!((seen - wanted).abs() < 0.03, "{shift}: {seen} instead of {wanted}");
        }
        assert!(!atom.hydrogens.basis.is_empty());
    }
    let state = s.app.state().unwrap();
    let oxygens: Vec<&Atom> = state.all::<Atom>().filter(|a| a.element == "O").collect();
    assert_eq!(oxygens.len(), 2);
    // All 18 hydrogens are on carbon; the hybridisation is not something the spectra say.
    assert!(oxygens.iter().all(|o| o.hydrogens.decided() == Some(0) && o.hybrid.is_open()));
}

#[test]
fn the_proposed_links_lead_to_the_right_structure() {
    let s = session();
    prepare(&s);
    s.run(Command::AtomsPropose {}).unwrap();
    for kind in [SpectrumKind::Cosy, SpectrumKind::Hmbc] {
        let spectrum = s.spectrum(kind);
        s.run(Command::LinksPropose { spectrum: spectrum.id, tolerance_indirect: 0.0, tolerance_proton: 0.0 }).unwrap();
    }
    let state = s.app.state().unwrap();
    let find = |c: f64, h: f64| {
        let (c, h) = (s.atom(c).id, s.atom(h).id);
        state.all::<Link>().find(|l| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b.contains(&h)).cloned()
    };
    // The correlation that spans four bonds is seen and held back, not used and not lost.
    assert_eq!(find(163.11, 17.83).unwrap().status, LinkStatus::Held);
    // The satellites of the methyl groups are recognised.
    for (c, h) in [(19.70, 14.57), (14.57, 19.70)] {
        assert!(find(c, h).is_none_or(|l| l.status == LinkStatus::Rejected), "{c}/{h}");
    }
    // Every correlation of the three methyl groups is used.
    for (c, h) in [
        (199.95, 19.70),
        (57.93, 19.70),
        (47.54, 19.70),
        (30.73, 19.70),
        (57.93, 17.83),
        (47.54, 17.83),
        (38.13, 17.83),
        (29.43, 17.83),
        (47.54, 14.57),
        (38.13, 14.57),
        (28.54, 14.57),
    ] {
        assert_eq!(find(c, h).map(|l| l.status), Some(LinkStatus::Used), "{c}/{h}");
    }
    if s.app.places.lsd.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none());
        eprintln!("skipped: LSD is missing");
        return;
    }
    let run = s.search();
    eprintln!("{:?}: {} structures, {} solutions, {:?}", run.outcome, run.structures, run.solutions, run.combinations);
    assert_eq!(run.outcome, SearchOutcome::Solutions);
    assert!(run.structures < 30, "{} structures", run.structures);
    assert!(s.found(&run).contains(&the_answer()), "the right structure is not among the candidates");
}
