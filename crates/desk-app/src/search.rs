//! Searches: the explicit ones, kept in the project, and the one that follows every change.

use crate::app::{App, Elapsed, Event, JobState, lock};
use crate::engines;
use crate::reasons;
use crate::settings::LiveLimits;
use case_engine::check::Violation;
use case_engine::engine::Unable;
use case_engine::search::{Cancel, Limits, Outcome, SearchResult, search_with};
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{
    Actor, Combination, EngineRun, Id, Kind, Origin, Removed, RunState, SearchOutcome, SearchSettings, UnusedPart,
};
use desk_core::problem_of::{Posed, pose};
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ts_rs::TS;

/// Structures of a finished run as stored beside the journal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredCandidates {
    /// Ids of the project's atoms in the order of the nodes of each structure; `#3` for one the project does not know.
    pub atoms: Vec<Id>,
    pub candidates: Vec<case_engine::search::Candidate>,
    /// What the project says and the engine did not use.
    #[serde(default)]
    pub unused: Vec<UnusedPart>,
    /// Found with an input written by hand: nothing else in the project has a part in them.
    #[serde(default)]
    pub by_hand: bool,
    /// Entries that exclude each other all by themselves, by the names the engine crate gives them.
    #[serde(default)]
    pub clash: Vec<String>,
    /// Why the engine could not work on the problem, or on some readings of it.
    #[serde(default)]
    pub unable: Option<Unable>,
}

impl StoredCandidates {
    fn of(posed: &Posed, atoms: Vec<Id>, result: SearchResult) -> Self {
        Self {
            atoms,
            candidates: result.candidates,
            unused: engines::unused(&result.unused),
            by_hand: posed.by_hand.is_some(),
            clash: result.clash,
            unable: result.unable,
        }
    }

    /// Each node of a structure is an atom of the project whose entries it satisfies.
    pub fn follows_entries(&self) -> bool {
        !self.by_hand && self.candidates.iter().flat_map(|c| &c.assignments).all(|s| s.assigned)
    }
}

pub const CANDIDATES: &str = "candidates.json";

pub(crate) fn outcome(o: Outcome) -> SearchOutcome {
    match o {
        Outcome::NoSolution => SearchOutcome::NoSolution,
        Outcome::Solutions => SearchOutcome::Solutions,
        Outcome::CombinationLimit => SearchOutcome::CombinationLimit,
        Outcome::SolutionLimit => SearchOutcome::SolutionLimit,
        Outcome::TimeLimit => SearchOutcome::TimeLimit,
        Outcome::Cancelled => SearchOutcome::Cancelled,
        Outcome::Refused => SearchOutcome::Refused,
        Outcome::Failed => SearchOutcome::Failed,
        Outcome::NotRun => SearchOutcome::NotRun,
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn reason(v: &Violation) -> String {
    match v {
        Violation::Link { id } | Violation::Rule { id } | Violation::Fragment { id } | Violation::Bond { id } => {
            id.clone()
        }
        Violation::TooManyLong => "long_range".into(),
        Violation::Atoms => "atoms".into(),
        Violation::Ring { size } => format!("ring:{size}"),
        Violation::Symmetry { class } => format!("equivalent:{class}"),
        Violation::Valence { element } => format!("valence:{element}"),
    }
}

pub(crate) fn parallel() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).clamp(1, 6))
}

fn limits(settings: &SearchSettings) -> Limits {
    Limits {
        time: Duration::from_secs(u64::from(settings.time_limit_s)),
        solutions: settings.max_solutions,
        combinations: settings.max_combinations as usize,
        parallel: parallel(),
    }
}

fn nothing_to_search() -> Refusal {
    Refusal {
        code: "invalid".into(),
        text: text!(
            "There are no atoms yet. Set the formula and build the atom list first.",
            "Es gibt noch keine Atome. Bitte zuerst Summenformel und Atomliste anlegen."
        ),
    }
}

/// Starts a search and returns at once; the outcome is recorded when it ends.
pub fn start(app: &Arc<App>, actor: &Actor, why: Option<String>, long_range: Option<u8>) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let mut settings = state.search();
    let mut posed = pose(&state);
    if let Some(n) = long_range {
        settings.long_range = n;
        posed.problem.long_range = n;
    }
    if posed.atoms.is_empty() && posed.by_hand.is_none() {
        return Err(nothing_to_search());
    }
    if let Some(text) = posed.unlike() {
        return Err(Refusal { code: "first".into(), text });
    }
    engines::admit(actor, &posed)?;
    // Everything that can be wrong before the start is said now and not in the outcome.
    let atoms = match &posed.by_hand {
        Some(_) => engines::atoms_of_text(&state, &posed, &engines::by_hand(app, &posed)?),
        None => {
            engines::chosen(app, &posed)?;
            posed.atoms.clone()
        }
    };
    let receipt = app.change(|desk| {
        let of_step = desk.journal().last_step();
        desk.record(actor, Command::SearchStart { long_range }, why, |tx| {
            let id = tx.new_id(Kind::Run);
            tx.put(EngineRun {
                id: id.clone(),
                engine: if posed.by_hand.is_some() { "lsd".into() } else { posed.engine.clone() },
                engine_version: engines::version(if posed.by_hand.is_some() { "lsd" } else { &posed.engine }).into(),
                state: RunState::Running,
                outcome: SearchOutcome::NotRun,
                settings: settings.clone(),
                of_step,
                problem: posed.fingerprint(),
                combinations: Vec::new(),
                combinations_skipped: 0,
                solutions: 0,
                structures: 0,
                removed: Vec::new(),
                seconds: 0.0,
                manual_input: posed.by_hand.is_some(),
                unused: Vec::new(),
                origin: Origin::of(actor),
            });
            Ok(Done::with(text!("Started a search", "Suche gestartet"), vec![id]))
        })
    })?;
    let Some(run) = receipt.created.first().cloned() else { return Ok(receipt) };
    let (job, cancel) = app.begin_job("search", Some(run.clone()));
    let app = Arc::clone(app);
    std::thread::spawn(move || {
        let limits = limits(&settings);
        let limit = limits.time.as_secs_f64();
        let result = run_engine(&app, &posed, limits, &cancel, &|p| {
            app.tell(Event::Job {
                job,
                kind: "search".into(),
                about: Some(run.clone()),
                state: JobState::Running {
                    done: p.combinations_done as u64,
                    total: Some(p.combinations as u64),
                    text: Some(before_check(p.solutions)),
                    time: Some(Elapsed { seconds: p.seconds, limit }),
                },
            });
        });
        let found = !result.candidates.is_empty();
        let recorded = record_result(&app, &run, &posed, atoms, result);
        if recorded.is_ok() && found {
            // Without the chemistry service there is no order; the candidates are there all the same.
            let _ = crate::candidates::record(&app, &Actor::App, None, &run);
        }
        let state = match recorded {
            Ok(()) => JobState::Finished,
            Err(e) => JobState::Failed { text: e.text },
        };
        app.end_job(job, "search", Some(run), state);
    });
    Ok(receipt)
}

/// What an engine lists are assignments of the signals; which structures they are, and whether they satisfy everything, is found
/// out afterwards.
fn before_check(solutions: u32) -> Text {
    text!(
        "{} ⟨assignment|assignments⟩ of the signals so far, before the check", "bisher {} ⟨Zuordnung|Zuordnungen⟩ der Signale, noch vor der Prüfung";
        solutions
    )
}

fn run_engine(
    app: &App,
    posed: &Posed,
    limits: Limits,
    cancel: &Cancel,
    watch: &(dyn Fn(case_engine::search::Progress) + Sync),
) -> SearchResult {
    let (engine, by_hand);
    let (engine, problem): (&dyn case_engine::engine::Engine, _) = if posed.by_hand.is_some() {
        match engines::by_hand(app, posed) {
            Ok(found) => by_hand = found,
            Err(e) => return SearchResult::without_run(Outcome::Refused, e.text.en),
        }
        // Compared with nothing but its own atoms.
        (&by_hand, by_hand.problem())
    } else {
        match engines::chosen(app, posed) {
            Ok(found) => engine = found,
            Err(e) => return SearchResult::without_run(Outcome::NotRun, e.text.en),
        }
        (&*engine, &posed.problem)
    };
    match Scratch::new(app) {
        Ok(scratch) => search_with(engine, problem, &scratch.0, limits, cancel, watch),
        Err(e) => SearchResult::without_run(Outcome::Failed, format!("{NO_ROOM} ({})", e.kind())),
    }
}

/// A search that failed is a fault, unlike one that finds nothing.
fn note_failure(app: &App, result: &SearchResult) {
    if matches!(result.outcome, Outcome::Failed | Outcome::Refused | Outcome::NotRun) {
        let code = format!("{:?}", result.outcome);
        crate::diagnostics::note(app, "engine", &code, result.message.as_deref().unwrap_or("no message"), &[]);
    }
}

/// Begins the message of a search whose folder could not be made.
const NO_ROOM: &str = "no room for the files of the engine";

/// Why there is no result, if that is no matter of the entries. What the entries have to do with it stands in the list of doubts.
fn trouble(result: &SearchResult) -> Option<Text> {
    if let Some(why) = &result.unable {
        return Some(reasons::unable(why));
    }
    let said = result.message.as_deref()?;
    match result.outcome {
        Outcome::NotRun if said == case_engine::engine::MISSING => Some(text!(
            "The program that searches is missing. It comes with the app: install the app again.",
            "Das Programm, das sucht, fehlt. Es kommt mit der App: Installiere sie noch einmal."
        )),
        _ if said.starts_with(NO_ROOM) => Some(text!(
            "The app cannot write into its own folder for temporary files. Perhaps the disk is full.",
            "Die App kann nicht in ihren eigenen Ordner für vorläufige Dateien schreiben. Vielleicht ist der Datenträger voll."
        )),
        // The words of the program itself; whoever reports the fault needs them.
        Outcome::NotRun | Outcome::Failed => {
            Some(text!("The program that searches reports: {}", "Das Programm, das sucht, meldet: {}"; said))
        }
        Outcome::Refused if said.starts_with("error") => Some(Text::same(said)),
        _ => None,
    }
}

/// A folder that disappears with the value.
pub(crate) struct Scratch(std::path::PathBuf);

impl Scratch {
    pub(crate) fn new(app: &App) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("search-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = app.places.scratch.join(name);
        std::fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

/// Puts away the folders of searches whose core was killed. An engine that still runs there is asked to stop first; the
/// folder of another core that is at work stays.
pub fn clear_leftovers(scratch: &std::path::Path) {
    let Ok(list) = std::fs::read_dir(scratch) else { return };
    let left: Vec<std::path::PathBuf> = list
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let core = name.to_str().and_then(|n| n.strip_prefix("search-")?.split_once('-'));
            let core = core.filter(|(_, n)| n.parse::<u64>().is_ok()).and_then(|(core, _)| core.parse::<u32>().ok());
            core.is_some_and(|core| core != std::process::id() && !leash::is_running(core))
        })
        .map(|entry| entry.path())
        .collect();
    if left.is_empty() {
        return;
    }
    left.iter().for_each(|folder| ask_to_stop(folder));
    // LSD looks about ten times per second. On Windows its folder cannot be removed before.
    std::thread::sleep(Duration::from_secs(1));
    for folder in left {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// LSD ends when it finds this file beside its input.
fn ask_to_stop(folder: &std::path::Path) {
    let Ok(list) = std::fs::read_dir(folder) else { return };
    for entry in list.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            ask_to_stop(&entry.path());
        } else if entry.file_name() == "solncounter" {
            let _ = std::fs::write(folder.join("stoplsd"), "");
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn record_result(app: &Arc<App>, id: &Id, posed: &Posed, atoms: Vec<Id>, result: SearchResult) -> Result<(), Refusal> {
    note_failure(app, &result);
    let engine_solutions: u32 = result.combinations.iter().map(|c| c.solutions).sum();
    let structures = result.candidates.len();
    let said = summary(result.outcome, structures);
    let inputs: Vec<&case_engine::lsd::Input> = result.combinations.iter().map(|c| &c.input).collect();
    let inputs = serde_json::to_vec(&inputs).unwrap_or_default();
    let combinations = result
        .combinations
        .iter()
        .map(|c| Combination {
            choices: c.choices.clone(),
            outcome: outcome(c.outcome),
            solutions: c.solutions,
            seconds: c.seconds,
            message: c.message.clone(),
        })
        .collect();
    let removed = result.removed.iter().map(|(v, n)| Removed { count: *n, because: reason(v) }).collect();
    let (how, seconds, skipped) = (result.outcome, result.seconds, result.skipped);
    let stored = StoredCandidates::of(posed, atoms, result);
    let unused = stored.unused.clone();
    let stored = serde_json::to_vec(&stored).unwrap_or_default();
    app.change(|desk| {
        // The lists go first: a run marked as done always has them.
        desk.store().put_artefact(id.as_str(), CANDIDATES, "application/json", &stored)?;
        desk.store().put_artefact(id.as_str(), "input.json", "application/json", &inputs)?;
        desk.record(&Actor::App, Command::AppRecord { what: "search".into() }, None, |tx| {
            let mut run = tx.get::<EngineRun>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
            run.state = RunState::Done;
            run.outcome = outcome(how);
            run.combinations = combinations;
            run.combinations_skipped = skipped;
            run.solutions = engine_solutions;
            run.structures = count(structures);
            run.removed = removed;
            run.unused = unused;
            run.seconds = seconds;
            tx.put(run);
            Ok(Done::new(said))
        })
    })
    .map(|_| ())
}

fn summary(outcome: Outcome, n: usize) -> Text {
    match outcome {
        Outcome::Solutions => text!(
            "Search finished: {} ⟨structure fits|structures fit⟩",
            "Suche beendet: {} ⟨Struktur passt|Strukturen passen⟩"; n
        ),
        Outcome::NoSolution => text!("Search finished: no structure fits", "Suche beendet: keine Struktur passt"),
        Outcome::TimeLimit => text!(
            "Search stopped by the time limit; {} ⟨structure|structures⟩ so far, there may be more",
            "Suche durch die Zeitgrenze beendet; bisher {} ⟨Struktur|Strukturen⟩, es kann mehr geben"; n
        ),
        Outcome::SolutionLimit => text!(
            "Search stopped at the largest number of assignments; {} ⟨structure|structures⟩ so far, there may be more",
            "Suche bei der größten Zahl von Zuordnungen beendet; bisher {} ⟨Struktur|Strukturen⟩, es kann mehr geben"; n
        ),
        Outcome::CombinationLimit => text!(
            "Not every combination was searched; {} ⟨structure|structures⟩ so far",
            "Nicht alle Kombinationen durchsucht; bisher {} ⟨Struktur|Strukturen⟩"; n
        ),
        Outcome::Cancelled => text!(
            "Search cancelled; {} ⟨structure|structures⟩ until then", "Suche abgebrochen; bis dahin {} ⟨Struktur|Strukturen⟩"; n
        ),
        Outcome::Refused => {
            text!(
                "The search could not begin; the doubts say why",
                "Die Suche konnte nicht beginnen; warum, steht bei den Zweifeln"
            )
        }
        Outcome::Failed => text!("Search failed", "Suche fehlgeschlagen"),
        Outcome::NotRun => text!("The search was not started", "Die Suche wurde nicht gestartet"),
    }
}

pub fn cancel(app: &Arc<App>, actor: &Actor, run: &Id) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let running = state.get::<EngineRun>(run).ok_or_else(|| Refusal::not_found(run))?;
    if running.state == RunState::Done {
        return Err(Refusal::invalid(text!("This search has already ended.", "Diese Suche ist schon beendet.")));
    }
    if matches!(actor, Actor::Ai { .. }) && running.origin != Origin::of(actor) {
        return Err(Refusal::not_allowed(text!(
            "This search was started by somebody else.",
            "Diese Suche hat jemand anderes gestartet."
        )));
    }
    app.cancel_about(run);
    Ok(Receipt {
        step: None,
        text: text!("Stopping the search", "Suche wird beendet"),
        created: vec![],
        changes: vec![],
        left_out: Text::default(),
    })
}

/// Marks runs that were going on when the app ended.
pub fn settle_interrupted(app: &Arc<App>) {
    let Ok(state) = app.state() else { return };
    let open: Vec<Id> =
        state.all::<EngineRun>().filter(|r| r.state == RunState::Running).map(|r| r.id.clone()).collect();
    for id in open {
        let marked = app.change(|desk| {
            desk.record(&Actor::App, Command::AppRecord { what: "interrupted".into() }, None, |tx| {
                let mut run = tx.get::<EngineRun>(&id).cloned().ok_or_else(|| Refusal::not_found(&id))?;
                run.state = RunState::Done;
                run.outcome = SearchOutcome::Cancelled;
                tx.put(run);
                Ok(Done::new(text!(
                    "The app ended during a search; it has no result",
                    "Die App wurde während einer Suche beendet; sie hat kein Ergebnis"
                )))
            })
        });
        // A damaged project is open for reading only; then the run stays as it was.
        if marked.is_err() {
            return;
        }
    }
}

/// What the search that follows every change knows at the moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Live {
    /// Fingerprint of the problem the numbers belong to.
    pub problem: String,
    pub state: LiveState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum LiveState {
    /// No atoms yet.
    Idle,
    /// The atoms do not add up to the formula, so that every structure would be of another compound.
    Unlike { text: Text },
    /// Switched off in the settings; nothing is known about the problem as it is now.
    Off,
    /// The LSD input was written by hand. It is searched on demand only, and the result does not follow the entries.
    ByHand,
    /// Told again every second: the time used, and what was found so far.
    Searching { time: Elapsed, text: Option<Text> },
    Done {
        outcome: SearchOutcome,
        structures: u32,
        assignments: u32,
        seconds: f64,
        /// Why there is no result, unless the entries are to blame.
        message: Option<Text>,
    },
}

pub struct LiveSearch {
    inner: Mutex<LiveInner>,
}

#[derive(Default)]
struct LiveInner {
    limits: LiveLimits,
    /// Problem searched last or at the moment.
    problem: String,
    cancel: Option<Cancel>,
    found: Option<(Live, Arc<StoredCandidates>)>,
    /// What the interface heard last, for one that asks later.
    told: Option<Live>,
}

impl LiveSearch {
    pub fn new(limits: LiveLimits) -> Self {
        Self { inner: Mutex::new(LiveInner { limits, ..LiveInner::default() }) }
    }

    pub fn switch(&self, app: &Arc<App>, on: bool) {
        let limits = LiveLimits { on, ..lock(&self.inner).limits.clone() };
        self.settle(app, &limits);
    }

    fn tell(&self, app: &App, live: Live) {
        lock(&self.inner).told = Some(live.clone());
        app.tell(Event::Live { live });
    }

    /// The same, unless another problem has taken over in the meantime.
    fn tell_of(&self, app: &App, live: Live) {
        let mut inner = lock(&self.inner);
        if inner.problem == live.problem {
            inner.told = Some(live.clone());
            app.tell(Event::Live { live });
        }
    }

    /// The state at this moment, a search still going on included.
    pub fn state(&self) -> Option<Live> {
        lock(&self.inner).told.clone()
    }

    /// New limits: what was found under the old ones is searched again.
    pub fn settle(&self, app: &Arc<App>, limits: &LiveLimits) {
        lock(&self.inner).limits = limits.clone();
        self.stop();
        self.follow(app);
    }

    pub fn stop(&self) {
        let mut inner = lock(&self.inner);
        if let Some(cancel) = inner.cancel.take() {
            cancel.cancel();
        }
        inner.problem.clear();
        inner.found = None;
        inner.told = None;
    }

    pub fn now(&self) -> Option<(Live, Arc<StoredCandidates>)> {
        lock(&self.inner).found.clone()
    }

    pub fn is_on(&self) -> bool {
        lock(&self.inner).limits.on
    }

    /// Looks whether the problem changed and, if so, searches again.
    pub fn follow(&self, app: &Arc<App>) {
        self.look(app, false);
    }

    /// Searches the problem as it is now although the search does not follow every change.
    pub fn once(&self, app: &Arc<App>) {
        self.look(app, true);
    }

    fn look(&self, app: &Arc<App>, asked: bool) {
        let Ok(state) = app.state() else { return };
        let posed = pose(&state);
        let problem = posed.fingerprint();
        let (cancel, limits) = {
            let mut inner = lock(&self.inner);
            if inner.problem == problem && (inner.found.is_some() || inner.cancel.is_some() || !asked) {
                return;
            }
            if let Some(old) = inner.cancel.take() {
                old.cancel();
            }
            inner.problem.clone_from(&problem);
            inner.found = None;
            if posed.by_hand.is_some() {
                drop(inner);
                self.tell(app, Live { problem, state: LiveState::ByHand });
                return;
            }
            if posed.atoms.is_empty() {
                drop(inner);
                self.tell(app, Live { problem, state: LiveState::Idle });
                return;
            }
            if let Some(text) = posed.unlike() {
                drop(inner);
                self.tell(app, Live { problem, state: LiveState::Unlike { text } });
                return;
            }
            if !inner.limits.on && !asked {
                drop(inner);
                self.tell(app, Live { problem, state: LiveState::Off });
                return;
            }
            let cancel = Cancel::default();
            inner.cancel = Some(cancel.clone());
            let limits = Limits {
                time: Duration::from_secs(u64::from(inner.limits.seconds)),
                solutions: inner.limits.solutions,
                combinations: 200,
                parallel: 2,
            };
            (cancel, limits)
        };
        let limit = limits.time.as_secs_f64();
        let begun = LiveState::Searching { time: Elapsed { seconds: 0.0, limit }, text: None };
        self.tell(app, Live { problem: problem.clone(), state: begun });
        let app = Arc::clone(app);
        std::thread::spawn(move || {
            // Several changes in a row lead to one search.
            std::thread::sleep(Duration::from_millis(120));
            if cancel.is_cancelled() {
                return;
            }
            let told = AtomicU64::new(0);
            let result = run_engine(&app, &posed, limits, &cancel, &|p| {
                // Most searches end within a second, and nobody reads faster than that.
                if p.seconds as u64 > told.load(Ordering::Relaxed) && !cancel.is_cancelled() {
                    told.store(p.seconds as u64, Ordering::Relaxed);
                    let time = Elapsed { seconds: p.seconds, limit };
                    let state = LiveState::Searching { time, text: Some(before_check(p.solutions)) };
                    app.live.tell_of(&app, Live { problem: problem.clone(), state });
                }
            });
            note_failure(&app, &result);
            let live = Live {
                problem: problem.clone(),
                state: LiveState::Done {
                    outcome: outcome(result.outcome),
                    structures: count(result.candidates.len()),
                    assignments: count(result.assignments()),
                    seconds: result.seconds,
                    message: trouble(&result),
                },
            };
            let stored = Arc::new(StoredCandidates::of(&posed, posed.atoms.clone(), result));
            {
                let mut inner = lock(&app.live.inner);
                // A newer problem has taken over: the numbers are of no interest any more.
                if inner.problem != problem || cancel.is_cancelled() {
                    return;
                }
                inner.found = Some((live.clone(), stored));
            }
            app.live.tell(&app, live);
        });
    }
}
