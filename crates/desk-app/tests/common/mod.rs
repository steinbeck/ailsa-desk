//! The example that comes with the app, worked through as far as a test needs it.
#![allow(dead_code)]

use desk_app::app::{App, Event, Places};
use desk_app::candidates::Candidate;
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{
    Actor, Atom, ConclusionKind, EngineRun, Id, Link, LinkKind, Peak, PeakRole, Ranking, RunState, Spectrum,
    SpectrumKind, Statement,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// 13C shifts of the substance, from the evaluation by hand.
const SHIFTS: [f64; 14] =
    [199.95, 163.11, 142.80, 117.32, 107.20, 57.93, 47.54, 38.13, 30.73, 29.43, 28.54, 19.70, 17.83, 14.57];

pub struct Session {
    pub app: Arc<App>,
    pub events: Receiver<Event>,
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
    Session { app, events, folder }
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
        self.work_through_without(&[]);
    }

    /// The same with some 13C signals taken for impurities, as happens to a weak quaternary carbon.
    pub fn work_through_without(&self, unseen: &[f64]) {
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
            .filter(|p| SHIFTS.iter().all(|s| (s - p.at[0]).abs() > 0.06 || unseen.contains(s)))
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

impl Session {
    /// True if engine and chemistry are there. In CI their absence is a failure.
    pub fn can_solve(&self) -> bool {
        let there = self.app.places.lsd.is_some() && self.app.places.chem.is_some();
        assert!(there || std::env::var_os("AILSA_DESK_REQUIRE_CHEM").is_none(), "LSD or the chemistry is missing");
        there
    }

    pub fn has_chem(&self) -> bool {
        let there = self.app.places.chem.is_some();
        assert!(there || std::env::var_os("AILSA_DESK_REQUIRE_CHEM").is_none(), "the chemistry is missing");
        there
    }

    /// Integrals, multiplets, the C=O a person sees at once, and a search.
    pub fn solve(&self) -> EngineRun {
        let proton = self.spectrum(SpectrumKind::Proton).id;
        for (from, to, protons) in STRETCHES {
            let id = self
                .run(Command::RangesAdd { spectrum: proton.clone(), from, to, protons: Some(protons) })
                .unwrap()
                .remove(0);
            let _ = self.run(Command::RangesAnalyse { range: id });
        }
        let oxygen = self.app.state().unwrap().all::<Atom>().find(|a| a.element == "O").unwrap().id.clone();
        self.app
            .run(
                &Actor::Human,
                Command::BondsAdd { a: self.atom(199.95).id, b: oxygen },
                Some("199.95 ppm is typical of C=O".into()),
            )
            .unwrap();
        self.search()
    }

    /// A search with the entries as they are, to its end.
    pub fn search(&self) -> EngineRun {
        let run = self.run(Command::SearchStart { long_range: None }).unwrap().remove(0);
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

    /// Ranks the candidates of a run and proposes the first, as a person would with the evidence at hand.
    pub fn conclude(&self, run: &EngineRun) {
        self.run(Command::CandidatesRank { run: run.id.clone() }).unwrap();
        let state = self.app.state().unwrap();
        let key = state.all::<Ranking>().last().unwrap().best[0].key.clone();
        let link = |c: f64, h: f64| {
            let (c, h) = (self.atom(c).id, self.atom(h).id);
            let state = self.app.state().unwrap();
            state
                .all::<Link>()
                .find(|l| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b == [h.clone()])
                .unwrap()
                .id
                .clone()
        };
        let statement = |text: &str, refs: Vec<Id>| Statement { text: text.into(), refs };
        self.run(Command::ConclusionDeclare {
            kind: ConclusionKind::Proposal,
            key: Some(key),
            support: vec![
                statement(
                    "The methyl group at 19.70 ppm sits on C-57.93: it reaches the ketone and three carbons of the cyclopentane.",
                    vec![link(199.95, 19.70), link(57.93, 19.70), link(47.54, 19.70)],
                ),
                statement("163.11 and 117.32 ppm fit a 3-acylfuran with an alkyl group at C-2.", vec![self.atom(163.11).id]),
            ],
            open: vec![statement(
                "The correlation 0.93 / 163.11 is strong but spans four bonds in this structure.",
                vec![link(163.11, 17.83)],
            )], run: None
        })
        .unwrap();
    }
}

/// Signals of the 1H spectrum as a person integrates them: limits and protons.
const STRETCHES: [(f64, f64, f64); 10] = [
    (7.335, 7.29, 1.0),
    (6.66, 6.615, 1.0),
    (2.905, 2.804, 1.0),
    (2.726, 2.6, 2.0),
    (1.87, 1.69, 2.0),
    (1.519, 1.376, 1.0),
    (1.27, 1.16, 1.0),
    (1.11, 1.06, 3.0),
    (0.96, 0.905, 3.0),
    (0.885, 0.835, 3.0),
];

/// Searches for the present entries and waits for the result.
pub fn settled(s: &Session) {
    s.app.live.once(&s.app);
    let wanted = desk_core::problem_of::pose(&s.app.state().unwrap()).fingerprint();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while s.app.live.now().is_none_or(|(live, _)| live.problem != wanted) {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Writes a file where `AILSA_DESK_LOOK` says, for looking at it.
pub fn keep(name: &str, content: &[u8]) {
    if let Some(folder) = std::env::var_os("AILSA_DESK_LOOK").map(PathBuf::from) {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), content).unwrap();
    }
}

/// Shortest paths between all atoms of a drawing, by the method of Floyd and Warshall.
fn paths(c: &Candidate) -> Vec<Vec<u32>> {
    let n = c.atoms.len();
    let mut d = vec![vec![999; n]; n];
    for (i, row) in d.iter_mut().enumerate() {
        row[i] = 0;
    }
    for b in &c.bonds {
        d[b.a as usize][b.b as usize] = 1;
        d[b.b as usize][b.a as usize] = 1;
    }
    for k in 0..n {
        for i in 0..n {
            for j in 0..n {
                d[i][j] = d[i][j].min(d[i][k] + d[k][j]);
            }
        }
    }
    d
}

/// Bonds between the nuclei of a correlation, counted on the drawing.
pub fn length(c: &Candidate, link: &Link) -> Option<u32> {
    let d = paths(c);
    let at = |ids: &[Id]| -> Vec<usize> {
        (0..c.atoms.len()).filter(|i| c.atoms[*i].id.as_ref().is_some_and(|id| ids.contains(id))).collect()
    };
    let proton = |i: &usize| c.atoms[*i].h > 0;
    // To the proton on the atom, and for COSY from the other proton as well.
    let further = if link.kind == LinkKind::Cosy { 2 } else { 1 };
    let from: Vec<usize> = at(&link.a).into_iter().filter(|i| link.kind != LinkKind::Cosy || proton(i)).collect();
    let to: Vec<usize> = at(&link.b).into_iter().filter(proton).collect();
    from.iter()
        .flat_map(|a| to.iter().map(move |b| (a, b)))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| d[*a][*b] + further)
        .min()
}

/// Folder of a public dataset below `$AILSA_DESK_TESTDATA`. What is missing is skipped with a note; with
/// `AILSA_DESK_REQUIRE_TESTDATA=1` a missing dataset of the subset `measuring` is an error, as in the tests of `spectro-dsp`.
pub fn testdata(id: &str) -> Option<PathBuf> {
    let root = std::env::var_os("AILSA_DESK_TESTDATA").map(PathBuf::from);
    let found = root.and_then(|r| [r.join(id), r.join("full").join(id)].into_iter().find(|p| p.is_dir()));
    if found.is_none() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/manifest.json");
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
        let sets = manifest["datasets"].as_array().unwrap();
        let measuring = |d: &serde_json::Value| d["subsets"].as_array().unwrap().iter().any(|s| s == "measuring");
        let wanted = sets.iter().any(|d| d["id"] == id && measuring(d));
        let required = std::env::var_os("AILSA_DESK_REQUIRE_TESTDATA").is_some_and(|v| v == "1");
        assert!(!(wanted && required), "{id} is missing: tools/testdata/fetch.py --subset measuring");
        eprintln!("skipped: no test data {id}");
    }
    found
}
