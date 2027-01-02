//! One running app: the open project, its jobs, and what the interface hears about them.

use crate::chem::{Chem, ChemProgram};
use crate::diagnostics::Problems;
use crate::search::{self, LiveSearch};
use crate::{measure, propose, settings};
use desk_core::command::Command;
use desk_core::desk::{Desk, Receipt};
use desk_core::exec::{Done, Refusal};
use desk_core::model::{Actor, Id, SearchSettings};
use desk_core::state::State;
use desk_core::store::StoreError;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use ts_rs::TS;

/// Where the parts of the installed app are. Everything the app writes goes below `data`.
#[derive(Debug, Clone)]
pub struct Places {
    /// Projects not yet saved elsewhere, settings, logs.
    pub data: PathBuf,
    /// Scratch space for engine runs.
    pub scratch: PathBuf,
    pub lsd: Option<PathBuf>,
    pub surge: Option<PathBuf>,
    pub chem: Option<ChemProgram>,
    /// Archive with the spectra of the tour.
    pub example: Option<PathBuf>,
}

/// What the interface is told without asking.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Not told to anybody: whoever passes events on answers here when everything before it is on its way.
    #[serde(skip)]
    #[ts(skip)]
    Mark(Sender<()>),
    /// A step was committed. The changes are exactly those of the journal entry.
    Committed {
        entry: Box<desk_core::journal::Entry>,
        undo: Option<Text>,
        redo: Option<Text>,
    },
    /// Another project is open, or none.
    ProjectChanged,
    Job {
        job: u64,
        kind: String,
        about: Option<Id>,
        state: JobState,
    },
    /// News of the search that follows every change.
    Live {
        live: search::Live,
    },
    ChemReady {
        ready: bool,
    },
    /// What happens in an AI run. Its state is also an entity of the project.
    Ai {
        run: Id,
        news: desk_ai::RunEvent,
    },
    /// News of the database of known compounds.
    Lookup {
        status: Box<crate::lookup::LookupStatus>,
    },
    /// A program from outside knocks, or its question is answered.
    Visitor {
        visitor: Box<crate::ai::visitors::Visitor>,
    },
    /// Whether the user's file holds everything done so far.
    Saved {
        saved: crate::workspace::Saved,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum JobState {
    Running {
        done: u64,
        total: Option<u64>,
        text: Option<Text>,
        /// How long it has been going, for work with a limit.
        time: Option<Elapsed>,
    },
    Finished,
    Cancelled,
    Failed {
        text: Text,
    },
}

/// Time used and time allowed, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub struct Elapsed {
    pub seconds: f64,
    pub limit: f64,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct App {
    pub places: Places,
    pub chem: Arc<Chem>,
    desk: Mutex<Option<Desk>>,
    /// The latest state, readable without waiting for a command in progress.
    latest: Mutex<Option<Arc<State>>>,
    events: Mutex<Sender<Event>>,
    jobs: Mutex<HashMap<u64, (Option<Id>, case_engine::search::Cancel)>>,
    next_job: AtomicU64,
    pub live: LiveSearch,
    pub settings: settings::Keeper,
    pub problems: Problems,
    /// List of all components with their licences, written by `tools/licences.py` when the app is packed.
    pub licences: OnceLock<PathBuf>,
    pub(crate) candidates: crate::candidates::Cache,
    pub(crate) spectra: crate::spectra::SpectrumCache,
    /// The database of known compounds. It is there or not, whatever project is open.
    pub lookup: crate::lookup::Library,
    pub(crate) workspace: crate::workspace::Workspace,
    pub(crate) bench: crate::preview::Bench,
    pub(crate) ai: crate::ai::Ai,
}

pub(crate) fn clock() -> desk_core::desk::Clock {
    Box::new(|| jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}

pub fn no_project() -> Refusal {
    Refusal { code: "no_project".into(), text: text!("No project is open.", "Es ist kein Projekt geöffnet.") }
}

pub(crate) fn cannot_open(e: &StoreError) -> Refusal {
    let text = match e {
        StoreError::NotAProject => {
            text!("This file is not an Ailsa-Desk project.", "Diese Datei ist kein Ailsa-Desk-Projekt.")
        }
        StoreError::TooNew { .. } => text!(
            "This project was written by a newer version of Ailsa-Desk. Please update the app to open it.",
            "Dieses Projekt stammt aus einer neueren Fassung von Ailsa-Desk. Bitte zum Öffnen die App aktualisieren."
        ),
        StoreError::Old { .. } => text!(
            "This project was written by an older version of Ailsa-Desk and could not be upgraded.",
            "Dieses Projekt stammt aus einer älteren Fassung von Ailsa-Desk und ließ sich nicht umstellen."
        ),
        StoreError::Damaged(what) => crate::why::because(
            "The project file is damaged: {}.",
            "Die Projektdatei ist beschädigt: {}.",
            &crate::why::damage(what),
        ),
        StoreError::Io(_) | StoreError::Full => {
            let why = e.reason();
            Text::new(
                format!("The project file cannot be opened: {}.", why.en),
                format!("Die Projektdatei lässt sich nicht öffnen: {}.", why.de),
            )
        }
    };
    Refusal { code: "cannot_open".into(), text }
}

impl App {
    pub fn new(places: Places, events: Sender<Event>) -> Arc<Self> {
        let usual = crate::ai::Equipment::usual(&places);
        Self::with(places, events, usual)
    }

    /// With another key store and another way to Claude Code than usual.
    pub fn with(places: Places, events: Sender<Event>, equipment: crate::ai::Equipment) -> Arc<Self> {
        let chem = Arc::new(Chem::new(places.chem.clone()));
        let lookup = crate::lookup::Library::new(&places.data);
        let settings = settings::Keeper::new(&places.data);
        let problems = Problems::new(&places.data);
        let ai = crate::ai::Ai::new(equipment, &places.data);
        Arc::new(Self {
            places,
            chem,
            desk: Mutex::new(None),
            latest: Mutex::new(None),
            events: Mutex::new(events),
            jobs: Mutex::default(),
            next_job: AtomicU64::new(1),
            live: LiveSearch::new(settings.now().live),
            settings,
            problems,
            licences: OnceLock::new(),
            candidates: crate::candidates::Cache::default(),
            spectra: crate::spectra::SpectrumCache::default(),
            lookup,
            workspace: crate::workspace::Workspace::default(),
            bench: crate::preview::Bench::default(),
            ai,
        })
    }

    /// Waits until everything told so far has been passed on. Only for a program that answers [`Event::Mark`].
    pub fn settle(&self) {
        let (done, passed) = std::sync::mpsc::channel();
        self.tell(Event::Mark(done));
        // If nobody passes events on any more there is nothing to wait for.
        let _ = passed.recv_timeout(std::time::Duration::from_secs(5));
    }

    pub fn tell(&self, event: Event) {
        // Nobody listening is not an error: the interface may be gone already.
        let _ = lock(&self.events).send(event);
    }

    pub(crate) fn install(self: &Arc<Self>, desk: Desk) {
        self.close();
        self.ai.agreements.look_up(&desk);
        *lock(&self.latest) = Some(Arc::new(desk.state().clone()));
        *lock(&self.desk) = Some(desk);
        self.tell(Event::ProjectChanged);
        self.settle_interrupted();
        self.live.follow(self);
    }

    /// Limits of the search other than the usual ones are recorded in the new project, where everybody can see them.
    pub(crate) fn limit(&self, desk: &mut Desk) -> Result<(), Refusal> {
        let (limits, usual) = (self.settings.now().search, settings::SearchLimits::default());
        if limits == usual {
            return Ok(());
        }
        desk.record(&Actor::App, Command::AppRecord { what: "limits".into() }, None, |tx| {
            tx.put(SearchSettings {
                time_limit_s: limits.seconds,
                max_solutions: limits.solutions,
                max_combinations: limits.combinations,
                ..SearchSettings::default()
            });
            Ok(Done::new(text!(
                "Limits of the search as set for new projects: {} s, {} assignments of the signals, {} combinations",
                "Grenzen der Suche wie für neue Projekte eingestellt: {} s, {} Zuordnungen der Signale, {} Kombinationen";
                limits.seconds, limits.solutions, limits.combinations
            )))
        })
        .map(|_| ())
    }

    /// Runs that were going on when the app ended are marked as such.
    fn settle_interrupted(self: &Arc<Self>) {
        search::settle_interrupted(self);
        self.ai_settle();
    }

    pub fn close(&self) {
        self.ai_leave();
        self.ai.visitors.forget_answers();
        for (_, (_, cancel)) in lock(&self.jobs).drain() {
            cancel.cancel();
        }
        self.live.stop();
        self.spectra.clear();
        self.bench.clear();
        self.candidates.clear();
        *lock(&self.desk) = None;
        *lock(&self.latest) = None;
    }

    pub fn with_desk<T>(&self, work: impl FnOnce(&mut Desk) -> Result<T, Refusal>) -> Result<T, Refusal> {
        work(lock(&self.desk).as_mut().ok_or_else(no_project)?)
    }

    pub fn state(&self) -> Result<Arc<State>, Refusal> {
        lock(&self.latest).clone().ok_or_else(no_project)
    }

    /// The state after an earlier step, for looking back; without one the present state.
    pub fn state_after(&self, step: Option<u64>) -> Result<Arc<State>, Refusal> {
        let Some(step) = step else { return self.state() };
        self.with_desk(|desk| {
            desk.journal()
                .state_after(step)
                .map(Arc::new)
                .map_err(|_| Refusal::invalid(text!("There is no step {step}.", "Einen Schritt {step} gibt es nicht.")))
        })
    }

    /// Carries out a command for whoever asks and tells the interface what changed.
    pub fn run(self: &Arc<Self>, actor: &Actor, command: Command, why: Option<String>) -> Result<Receipt, Refusal> {
        // Before anything is read from disk or started: some commands do their work before they reach the journal.
        self.with_desk(|desk| desk.admit(actor, &command, why.as_deref()))?;
        match &command {
            Command::SearchStart { long_range } => return search::start(self, actor, why, *long_range),
            Command::CandidatesRank { run } => return crate::candidates::record(self, actor, why, run),
            Command::SearchCancel { run } => return search::cancel(self, actor, run),
            Command::DataImport { paths } => return crate::spectra::import(self, actor, paths),
            Command::FormulaFromFile { source, offer } => {
                return crate::formula_file::take(self, actor, why, source, *offer);
            }
            Command::FormulasDecline {} => return crate::formula_file::decline(self, actor, why),
            Command::SampleSet { formula, charge, .. } if formula.is_some() || charge.is_some() => {
                return crate::formula_file::entered(self, actor, command, why);
            }
            Command::PeaksPick { spectrum, min_snr, region } => {
                return measure::pick(self, actor, why, spectrum, *min_snr, region.as_ref());
            }
            Command::PeaksAdd { spectrum, at, snap, reach } => {
                return measure::add(self, actor, why, spectrum, at, *snap, reach.as_deref());
            }
            Command::PeaksMove { peak, at } => return measure::move_to(self, actor, why, peak, at),
            Command::RangesAdd { spectrum, from, to, protons } => {
                return measure::range_add(self, actor, why, spectrum, (*from, *to), *protons);
            }
            Command::RangesDetect { spectrum, min_snr } => {
                return measure::ranges_detect(self, actor, why, spectrum, *min_snr);
            }
            Command::RangesSet { range, from, to, protons, multiplet, atoms } => {
                return measure::range_set(
                    self,
                    actor,
                    why,
                    range,
                    *from,
                    *to,
                    *protons,
                    multiplet.as_ref(),
                    atoms.as_ref(),
                );
            }
            Command::RangesAnalyse { range } => return measure::range_analyse(self, actor, why, range),
            Command::SpectrumProcess { spectrum, recipe } => {
                return measure::process(self, actor, why, spectrum, recipe);
            }
            Command::SpectrumAutoPhase { spectrum } => return measure::auto_phase(self, actor, why, spectrum),
            Command::SpectrumShowVersion { spectrum, part } => {
                return measure::show_version(self, actor, why, spectrum, part);
            }
            Command::SpectrumReference { spectrum, dimension, from, to, linked } => {
                return measure::reference(self, actor, why, spectrum, *dimension, (*from, *to), *linked);
            }
            Command::ConsentGive { .. } => return crate::ai::consent::give(self, actor, &command, why),
            Command::ConsentWithdraw { consent } => return crate::ai::consent::withdraw(self, actor, consent),
            Command::AtomsPropose {} => return propose::atoms(self, actor, why),
            Command::LinksPropose { spectrum, tolerance_indirect, tolerance_proton } => {
                return propose::links(self, actor, why, spectrum, *tolerance_indirect, *tolerance_proton);
            }
            Command::ConclusionDeclare { .. } => return crate::conclude::declare(self, actor, command, why),
            _ => {}
        }
        self.change(|desk| desk.run(actor, command, why))
    }

    /// Any change of the project goes through here, so that nobody is left with an old picture.
    pub fn change(
        self: &Arc<Self>,
        work: impl FnOnce(&mut Desk) -> Result<Receipt, Refusal>,
    ) -> Result<Receipt, Refusal> {
        let receipt = self.with_desk(|desk| {
            let receipt = work(desk)?;
            if let Some(entry) = receipt.step.and_then(|s| desk.journal().entry(s)) {
                *lock(&self.latest) = Some(Arc::new(desk.state().clone()));
                self.tell(Event::Committed {
                    entry: Box::new(entry.clone()),
                    undo: desk.journal().next_undo().map(|e| e.text.clone()),
                    redo: desk.journal().next_redo().map(|e| e.text.clone()),
                });
            }
            Ok(receipt)
        })?;
        if receipt.step.is_some() {
            self.touched();
            self.live.follow(self);
            self.ai_follow();
        }
        Ok(receipt)
    }

    /// Registers a job; the returned flag stops it.
    pub fn begin_job(&self, kind: &str, about: Option<Id>) -> (u64, case_engine::search::Cancel) {
        let job = self.next_job.fetch_add(1, Ordering::Relaxed);
        let cancel = case_engine::search::Cancel::default();
        lock(&self.jobs).insert(job, (about.clone(), cancel.clone()));
        self.tell(Event::Job {
            job,
            kind: kind.to_owned(),
            about,
            state: JobState::Running { done: 0, total: None, text: None, time: None },
        });
        (job, cancel)
    }

    pub fn end_job(&self, job: u64, kind: &str, about: Option<Id>, state: JobState) {
        lock(&self.jobs).remove(&job);
        self.tell(Event::Job { job, kind: kind.to_owned(), about, state });
    }

    pub fn cancel_job(&self, job: u64) {
        if let Some((_, cancel)) = lock(&self.jobs).get(&job) {
            cancel.cancel();
        }
    }

    /// Whether a job that works on an entity is still going on.
    pub fn is_busy_with(&self, id: &Id) -> bool {
        lock(&self.jobs).values().any(|(about, _)| about.as_ref() == Some(id))
    }

    /// Stops all jobs that work on an entity.
    pub fn cancel_about(&self, id: &Id) {
        for (about, cancel) in lock(&self.jobs).values() {
            if about.as_ref() == Some(id) {
                cancel.cancel();
            }
        }
    }
}
