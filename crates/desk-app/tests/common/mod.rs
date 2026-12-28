//! The example that comes with the app, worked through as far as a test needs it.
#![allow(dead_code)]

use desk_app::app::{App, Event, Places};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Id, Peak, PeakRole, Spectrum, SpectrumKind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// 13C shifts of the substance, from the evaluation by hand.
const SHIFTS: [f64; 14] =
    [199.95, 163.11, 142.80, 117.32, 107.20, 57.93, 47.54, 38.13, 30.73, 29.43, 28.54, 19.70, 17.83, 14.57];

pub struct Session {
    pub app: Arc<App>,
    _events: Receiver<Event>,
    pub folder: tempfile::TempDir,
}

/// Engines and chemistry are used if the environment names them.
pub fn session() -> Session {
    let folder = tempfile::tempdir().unwrap();
    let (tell, events) = channel();
    let file = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_file());
    let chem = std::env::var_os("AILSA_DESK_CHEM_RUNTIME").map(PathBuf::from).filter(|p| p.is_dir());
    let places = Places {
        data: folder.path().join("data"),
        scratch: folder.path().join("scratch"),
        lsd: file("AILSA_DESK_LSD"),
        surge: file("AILSA_DESK_SURGE"),
        chem: chem.and_then(|folder| desk_app::chem::ChemProgram::in_folder(&folder).ok()),
        example: None,
    };
    let app = App::new(places, tell);
    app.live.switch(&app, false);
    app.new_project().unwrap();
    Session { app, _events: events, folder }
}

impl Session {
    pub fn run(&self, command: Command) -> Result<Vec<Id>, Refusal> {
        self.app.run(&Actor::Human, command, None).map(|r| r.created)
    }

    pub fn spectrum(&self, kind: SpectrumKind) -> Spectrum {
        self.app.state().unwrap().all::<Spectrum>().find(|s| s.kind == kind).cloned().unwrap()
    }

    pub fn atom(&self, shift: f64) -> Atom {
        let state = self.app.state().unwrap();
        state.all::<Atom>().find(|a| a.shift.is_some_and(|s| (s - shift).abs() < 0.06)).cloned().unwrap()
    }

    pub fn import(&self) {
        let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/example/example-1.zip");
        self.run(Command::DataImport { paths: vec![example.to_string_lossy().into_owned()] }).unwrap();
    }

    /// Formula, 13C peaks, atoms, integrals and the correlations of COSY and HMBC as the app proposes them.
    pub fn work_through(&self) {
        self.import();
        self.run(Command::SampleSet {
            formula: Some("C14H18O2".into()),
            charge: None,
            solvent: None,
            exact_mass: None,
        })
        .unwrap();
        let carbon = self.spectrum(SpectrumKind::Carbon).id;
        self.run(Command::PeaksPick { spectrum: carbon.clone(), min_snr: 8.0, region: None }).unwrap();
        let state = self.app.state().unwrap();
        let foreign: Vec<Id> = state
            .all::<Peak>()
            .filter(|p| p.spectrum == carbon && p.role == PeakRole::Signal)
            .filter(|p| SHIFTS.iter().all(|s| (s - p.at[0]).abs() > 0.06))
            .map(|p| p.id.clone())
            .collect();
        if !foreign.is_empty() {
            self.run(Command::PeaksSetRole { peaks: foreign, role: PeakRole::Impurity }).unwrap();
        }
        self.run(Command::AtomsPropose {}).unwrap();
        for kind in [SpectrumKind::Cosy, SpectrumKind::Hmbc] {
            let spectrum = self.spectrum(kind).id;
            self.run(Command::LinksPropose { spectrum, tolerance_indirect: 0.0, tolerance_proton: 0.0 }).unwrap();
        }
    }
}

/// Writes a file where `AILSA_DESK_LOOK` says, for looking at it.
pub fn keep(name: &str, content: &[u8]) {
    if let Some(folder) = std::env::var_os("AILSA_DESK_LOOK").map(PathBuf::from) {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), content).unwrap();
    }
}
