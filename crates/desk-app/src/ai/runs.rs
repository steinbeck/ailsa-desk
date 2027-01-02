//! AI runs of the open project: started, held, continued and ended here. What a run does itself is in `desk-ai`; this
//! module connects it with the project and keeps its record.
//!
//! Order of locks: the project first, then the list of runs. Nothing here waits for a run while it holds either.

use super::consent;
use super::describe;
use super::services::{self, Destination, Limits, Service};
use super::strategy::{self, Strategy};
use super::tools::{Access, Answer, AskPerson, CaseTools};
use crate::app::{App, Event, lock};
use crate::formula_file;
use desk_ai::transcript::{ImageRef, Line, Record, Speaker};
use desk_ai::{Call, Host, Past, Plan, Run, RunEvent, ToolOutput, ToolSpec, Tools, Verdict};
use desk_core::command::Command;
use desk_core::exec::{Done, Refusal};
use desk_core::journal::Entry;
use desk_core::model::{Actor, AiRole, AiRun, AiState, Conclusion, ConclusionKind, Id, Kind, Usage, Wish};
use desk_core::text;
use desk_core::text::{Language, Text};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::Duration;
use ts_rs::TS;

/// How long the end of a run is waited for when its project is closed. A tool that does not notice that it was stopped is
/// left behind earlier than that.
const FAREWELL: Duration = Duration::from_secs(15);

/// What a person sets when they start a run.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// None: the one set as usual.
    #[serde(default)]
    pub service: Option<String>,
    /// None: as set for the service.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    /// None: as set for all runs.
    #[serde(default)]
    pub limits: Option<Limits>,
    /// In which the AI writes; the interface knows it if the settings follow the system.
    #[serde(default)]
    pub language: Option<Language>,
}

/// A second AI that tries to refute the present conclusion.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// None: the one that stands.
    #[serde(default)]
    pub conclusion: Option<Id>,
    #[serde(default)]
    pub service: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub limits: Option<Limits>,
    #[serde(default)]
    pub language: Option<Language>,
}

/// How a run goes on that stopped for whatever reason. What is not said stays as it was.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resume {
    pub run: Id,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub service: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub limits: Option<Limits>,
}

/// A run that is going on, for an interface that has just been opened.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Now {
    pub run: Id,
    pub state: AiState,
    pub usage: Usage,
}

/// A line of a transcript with its number.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Said {
    #[ts(type = "number")]
    pub n: u64,
    /// The last step of the record when this was written.
    #[ts(type = "number")]
    pub after_step: u64,
    #[serde(flatten)]
    pub record: Record,
}

/// Which use of a tool is meant.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhichCall {
    /// As the events and the transcript name it.
    Call(String),
    /// The one that led to this step of the record.
    Step(u64),
}

/// One use of a tool by an AI.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Called {
    pub call: String,
    pub tool: String,
    #[ts(type = "unknown")]
    pub input: Value,
    /// What the app answered, word by word. None while it is still at work.
    pub answer: Option<String>,
    /// Pictures the answer held; the app can draw them again.
    pub pictures: Vec<ImageRef>,
    pub is_error: bool,
}

/// What an AI is told before it begins.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Instructions {
    pub role: AiRole,
    /// The run records the same characters.
    pub version: String,
    pub text: String,
    /// Of the run, if it is about one.
    pub model: Option<String>,
    /// A run that began now would get the same.
    pub is_current: bool,
}

/// The call that led to a step: made before it, answered after it, with this name. Where several were under way at once, the
/// one with the reason of the step, then the one answered first.
fn call_of(lines: &[Said], entry: &Entry) -> Option<String> {
    let plain = |name: &str| name.replace(|c: char| !c.is_alphanumeric(), "_");
    let wanted = plain(entry.command.name());
    let answered = |name: &str| {
        lines.iter().find_map(|s| match &s.record.line {
            Line::Result { call, .. } if call == name => Some(s.after_step),
            _ => None,
        })
    };
    let fitting = lines.iter().filter_map(|s| match &s.record.line {
        Line::Call { call, tool, input } if plain(tool) == wanted && s.after_step < entry.step => {
            let after = answered(call).unwrap_or(u64::MAX);
            let why = input.get("why").and_then(Value::as_str).map(str::trim).filter(|w| !w.is_empty());
            (after >= entry.step).then_some((why != entry.why.as_deref(), after, call))
        }
        _ => None,
    });
    fitting.min_by_key(|(other, after, _)| (*other, *after)).map(|(.., call)| call.clone())
}

#[derive(Default)]
pub struct Runs {
    going: Mutex<Vec<Arc<Going>>>,
    /// Runs that have ended and whose end is just being written into the project.
    settling: Mutex<u32>,
    settled: Condvar,
}

/// The end of a run is being written for as long as this exists.
struct Settling<'a>(&'a Runs);

impl Drop for Settling<'_> {
    fn drop(&mut self) {
        *lock(&self.0.settling) -= 1;
        self.0.settled.notify_all();
    }
}

struct Going {
    id: Id,
    role: AiRole,
    actor: Actor,
    to: Destination,
    run: Mutex<Option<Run>>,
    /// The run has come to its end and is let go: it holds the tools, and these hold the app.
    ended: AtomicBool,
    /// Last step the AI was told about. It knows of it as soon as it begins its next answer.
    handed: AtomicU64,
    /// The project is being closed: no more tools, and the end is an interruption.
    leaving: AtomicBool,
    /// The project is closed. Whatever still comes belongs to no open project.
    gone: AtomicBool,
}

impl Going {
    fn run(&self) -> Option<Run> {
        lock(&self.run).clone()
    }
    fn is_leaving(&self) -> bool {
        self.leaving.load(Ordering::SeqCst)
    }

    /// What others changed since the AI was last told.
    fn news(&self, app: &App) -> Option<String> {
        app.with_desk(|desk| {
            if self.gone.load(Ordering::SeqCst) {
                return Ok(None);
            }
            let from = desk.guard().seen(self.id.as_str()).max(self.handed.load(Ordering::SeqCst));
            let journal = desk.journal();
            let steps: Vec<_> = journal.since(from, &self.actor).collect();
            let words = (!steps.is_empty()).then(|| describe::steps(steps));
            self.handed.store(journal.last_step(), Ordering::SeqCst);
            Ok(words)
        })
        .ok()
        .flatten()
    }

    /// The AI begins an answer and knows everything it was told before.
    fn turn(&self, app: &App) {
        let _ = app.with_desk(|desk| {
            if !self.gone.load(Ordering::SeqCst) {
                desk.guard().saw(self.id.as_str(), self.handed.load(Ordering::SeqCst));
            }
            Ok(())
        });
    }

    fn write(&self, app: &App, line: &str) {
        let written = app.with_desk(|desk| {
            if self.gone.load(Ordering::SeqCst) {
                return Ok(());
            }
            // The words of the AI and the steps of the record are shown in one order.
            let step = desk.journal().last_step();
            let line = line.strip_prefix('{').map(|rest| format!("{{\"after_step\":{step},{rest}"));
            desk.store().add_line(self.id.as_str(), &line.unwrap_or_default()).map(|_| ()).map_err(Refusal::from)
        });
        if let Err(refusal) = written {
            // Without a record the run cannot be continued later; it goes on nevertheless.
            crate::diagnostics::note(app, "ai", &refusal.code, &refusal.text.en, &[]);
        }
    }

    /// Writes a new state into the project.
    fn note(self: &Arc<Self>, app: &Arc<App>, state: &AiState) {
        let state = if self.is_leaving() {
            if state.is_live() {
                return;
            }
            AiState::Interrupted
        } else {
            state.clone()
        };
        let usage = self.run().map(|run| run.usage());
        let mut _settling = None;
        if !state.is_live() {
            // From here on nobody finds the run any more, so whoever closes the project has to be told of it this way.
            _settling = Some(app.ai.runs.settle());
            {
                let mut run = lock(&self.run);
                self.ended.store(true, Ordering::SeqCst);
                *run = None;
            }
            app.ai.runs.forget(self);
            let _ = app.with_desk(|desk| {
                if !self.gone.load(Ordering::SeqCst) {
                    desk.guard().leave(self.id.as_str());
                }
                Ok(())
            });
        }
        let told = self.handed.load(Ordering::SeqCst);
        let noted = record(app, &self.id, |run| {
            if self.gone.load(Ordering::SeqCst) {
                return None;
            }
            let text = sentence(&state, run.role);
            run.state = state;
            run.told = run.told.max(told);
            if let Some(usage) = usage {
                run.usage = usage;
            }
            Some(text)
        });
        if let Err(refusal) = noted {
            crate::diagnostics::note(app, "ai", &refusal.code, &refusal.text.en, &[]);
        }
    }
}

/// Changes the entity of a run in the name of the app. None: leave it.
fn record(app: &Arc<App>, id: &Id, change: impl FnOnce(&mut AiRun) -> Option<Text>) -> Result<(), Refusal> {
    app.change(|desk| {
        desk.record(&Actor::App, Command::AppRecord { what: "ai_run".into() }, None, |tx| {
            let mut run = tx.get::<AiRun>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
            let Some(text) = change(&mut run) else { return Ok(Done::new(Text::default())) };
            tx.put(run);
            Ok(Done::new(text))
        })
    })
    .map(|_| ())
}

/// The state of a run as a line of the record.
fn sentence(state: &AiState, role: AiRole) -> Text {
    let (en, de) = match role {
        AiRole::Solver => ("AI", "KI"),
        AiRole::Reviewer => ("Reviewing AI", "Prüfende KI"),
    };
    let (what_en, what_de): (String, String) = match state {
        AiState::Running => ("goes on".into(), "arbeitet weiter".into()),
        AiState::Paused => ("paused by the user".into(), "angehalten".into()),
        AiState::Asking { wants: Some(_), .. } => {
            ("asks for agreement to a change".into(), "bittet um Zustimmung zu einer Änderung".into())
        }
        AiState::Asking { question, .. } => (format!("asks: {question}"), format!("fragt: {question}")),
        AiState::TakenOver => ("waits, the user has taken over".into(), "wartet, der Mensch hat übernommen".into()),
        AiState::Finished => ("has finished".into(), "ist fertig".into()),
        AiState::Stopped => ("stopped by the user".into(), "vom Menschen beendet".into()),
        AiState::LimitReached { .. } => ("stopped at the limit".into(), "an der Grenze angehalten".into()),
        AiState::QuotaUsedUp { .. } => {
            ("stopped: the quota is used up".into(), "angehalten: Kontingent aufgebraucht".into())
        }
        AiState::Refused { .. } => {
            ("stopped: the model declined".into(), "angehalten: das Modell hat abgelehnt".into())
        }
        AiState::NotSignedIn => ("stopped: not signed in".into(), "angehalten: nicht angemeldet".into()),
        AiState::Offline => ("stopped: no connection".into(), "angehalten: keine Verbindung".into()),
        AiState::OtherModel { asked, got } => (
            format!("stopped: {got} answered instead of {asked}"),
            format!("angehalten: {got} hat statt {asked} geantwortet"),
        ),
        AiState::Interrupted => (
            "interrupted, because the project was closed".into(),
            "unterbrochen, weil das Projekt geschlossen wurde".into(),
        ),
        AiState::Unavailable => {
            ("stopped: the service is disturbed".into(), "angehalten: der Dienst ist gestört".into())
        }
        AiState::NotReady { text } | AiState::Failed { text } => {
            (format!("stopped: {}", text.en), format!("angehalten: {}", text.de))
        }
    };
    Text::new(format!("{en} {what_en}"), format!("{de} {what_de}"))
}

/// The tools of a run, closed as soon as the project is.
struct Tied {
    tools: CaseTools,
    going: Arc<Going>,
}

impl Tools for Tied {
    fn list(&self) -> Vec<ToolSpec> {
        self.tools.list()
    }
    fn call(&self, name: &str, input: Value, call: &Call) -> ToolOutput {
        if self.going.is_leaving() {
            return ToolOutput::error("The project is being closed. Nothing was done.");
        }
        self.tools.call(name, input, call)
    }
    fn unknown(&self, name: &str) -> Option<ToolOutput> {
        self.tools.unknown(name)
    }
}

/// Puts the wish of an AI to change what a person decided to that person.
fn ask_person() -> AskPerson {
    Arc::new(|wish: Wish, call: &Call| match call.wish(wish) {
        Some(Verdict::Agreed) => Answer::Yes,
        Some(Verdict::Declined(remark)) => Answer::No(remark),
        None => Answer::Nobody,
    })
}

fn host(app: &Arc<App>, going: &Arc<Going>) -> Host {
    let access = match going.role {
        AiRole::Solver => Access::Solve,
        AiRole::Reviewer => Access::Review,
    };
    let tools = CaseTools::new(Arc::clone(app), going.actor.clone(), access).asking(ask_person());
    // The run must not keep the app alive through its callbacks; the tools end with the run.
    let with = |going: &Arc<Going>| -> (Weak<App>, Arc<Going>) { (Arc::downgrade(app), Arc::clone(going)) };
    Host {
        tools: Arc::new(Tied { tools, going: Arc::clone(going) }),
        news: {
            let (app, going) = with(going);
            Arc::new(move || going.news(&*app.upgrade()?))
        },
        asking: {
            let app = Arc::downgrade(app);
            Arc::new(move || app.upgrade().is_some_and(|app| formula_file::is_asking(&app)))
        },
        turn: {
            let (app, going) = with(going);
            Arc::new(move || {
                if let Some(app) = app.upgrade() {
                    going.turn(&app);
                }
            })
        },
        events: {
            let (app, going) = with(going);
            Arc::new(move |news| {
                let Some(app) = app.upgrade() else { return };
                if let RunEvent::State { state } = &news {
                    going.note(&app, state);
                }
                if !going.gone.load(Ordering::SeqCst) {
                    app.tell(Event::Ai { run: going.id.clone(), news });
                }
            })
        },
        transcript: {
            let (app, going) = with(going);
            Arc::new(move |line| {
                if let Some(app) = app.upgrade() {
                    going.write(&app, &line);
                }
            })
        },
    }
}

fn busy() -> Refusal {
    Refusal {
        code: "busy".into(),
        text: text!(
            "An AI is already working on this case. Only one at a time can do that.",
            "An diesem Fall arbeitet schon eine KI. Das kann nur eine zur selben Zeit."
        ),
    }
}

fn not_running() -> Refusal {
    Refusal {
        code: "not_running".into(),
        text: text!("No AI is working at the moment.", "Es arbeitet gerade keine KI."),
    }
}

impl Runs {
    fn all(&self) -> Vec<Arc<Going>> {
        lock(&self.going).clone()
    }

    fn settle(&self) -> Settling<'_> {
        *lock(&self.settling) += 1;
        Settling(self)
    }

    /// Waits until the end of every run is in the project.
    fn wait_until_settled(&self) {
        let open = lock(&self.settling);
        let done = self.settled.wait_timeout_while(open, FAREWELL, |n| *n > 0);
        drop(done.unwrap_or_else(PoisonError::into_inner));
    }

    fn forget(&self, done: &Arc<Going>) {
        lock(&self.going).retain(|g| !Arc::ptr_eq(g, done));
    }

    pub(crate) fn is_at_work(&self) -> bool {
        !lock(&self.going).is_empty()
    }

    /// Takes the only place there is: a reviewer has to look at something that stands still.
    fn enter(&self, going: &Arc<Going>) -> Result<(), Refusal> {
        let mut all = lock(&self.going);
        if !all.is_empty() {
            return Err(busy());
        }
        all.push(Arc::clone(going));
        Ok(())
    }
}

/// Everything decided about a run before it begins.
struct Ready {
    service_id: String,
    service: Service,
    to: Destination,
    provider: Arc<dyn desk_ai::Provider>,
    model: String,
    effort: Option<String>,
}

impl Ready {
    fn new(app: &Arc<App>, id: &str, model: Option<String>, effort: Option<String>) -> Result<Self, Refusal> {
        let service = services::find(app, id)?;
        let model = model.unwrap_or_else(|| service.model.clone()).trim().to_owned();
        if model.is_empty() {
            return Err(Refusal::invalid(text!("Please choose a model.", "Bitte ein Modell wählen.")));
        }
        let to = service.destination(&model);
        // Said before the key is taken out of its store, which may ask the person for permission.
        consent::require(app, &*app.state()?, &to)?;
        let effort = effort.or_else(|| service.effort.clone()).filter(|e| !e.trim().is_empty());
        let provider = services::provider(app, id, &service)?;
        Ok(Self { service_id: id.to_owned(), service, to, provider, model, effort })
    }
}

impl App {
    fn language(&self, said: Option<Language>) -> Language {
        self.settings.now().language.or(said).unwrap_or(Language::En)
    }

    /// Starts an AI that works on the case. Returns the run at once.
    pub fn ai_start(self: &Arc<Self>, wanted: Start) -> Result<Id, Refusal> {
        if formula_file::is_asking(self) {
            return Err(formula_file::first_the_answer());
        }
        let ready = Ready::new(self, &self.service_or_usual(wanted.service), wanted.model, wanted.effort)?;
        let language = self.language(wanted.language);
        let message = match wanted.message.filter(|m| !m.trim().is_empty()) {
            Some(words) => (words, Speaker::User),
            None => {
                let usual = text!(
                    "Determine the constitution of the compound in this project.",
                    "Bestimme die Konstitution der Verbindung in diesem Projekt."
                );
                (usual.get(language).to_owned(), Speaker::App)
            }
        };
        self.begin(ready, wanted.limits, AiRole::Solver, None, strategy::solver(language), message)
    }

    /// Starts an AI that tries to refute a conclusion. It sees the data, the entries and the conclusion, but none of the
    /// reasons an AI gave for them, and it can change nothing except record its verdict.
    pub fn ai_review(self: &Arc<Self>, wanted: Look) -> Result<Id, Refusal> {
        if formula_file::is_asking(self) {
            return Err(formula_file::first_the_answer());
        }
        let state = self.state()?;
        let standing = match &wanted.conclusion {
            Some(id) => state.get::<Conclusion>(id).filter(|c| !c.withdrawn),
            None => state.all::<Conclusion>().filter(|c| !c.withdrawn).last(),
        };
        let standing = standing.ok_or_else(|| {
            Refusal::invalid(text!(
                "There is no conclusion that could be reviewed.",
                "Es gibt keinen Schluss, der sich prüfen ließe."
            ))
        })?;
        let ready = Ready::new(self, &self.service_or_usual(wanted.service), wanted.model, wanted.effort)?;
        let language = self.language(wanted.language);
        let what = match (standing.kind, &standing.smiles) {
            (ConclusionKind::Proposal, Some(smiles)) => {
                let key = standing.key.as_deref().unwrap_or("");
                text!("the structure {} ({})", "die Struktur {} ({})"; smiles, key)
            }
            (ConclusionKind::Proposal, None) => text!("a structure", "eine Struktur"),
            (ConclusionKind::Undecided, _) => {
                text!("that several structures remain possible", "dass mehrere Strukturen möglich bleiben")
            }
            (ConclusionKind::NothingFits, _) => {
                text!("that no structure fits the data", "dass keine Struktur zu den Daten passt")
            }
            (ConclusionKind::NotEnoughData, _) => {
                text!("that the data are not sufficient", "dass die Daten nicht ausreichen")
            }
        };
        let message = Text::new(
            format!("Conclusion {} of this project is {}. Try to refute it.", standing.id, what.en),
            format!("Der Schluss {} dieses Projekts lautet: {}. Versuche, ihn zu widerlegen.", standing.id, what.de),
        );
        let message = (message.get(language).to_owned(), Speaker::App);
        let about = Some(standing.id.clone());
        self.begin(ready, wanted.limits, AiRole::Reviewer, about, strategy::reviewer(language), message)
    }

    fn service_or_usual(&self, id: Option<String>) -> String {
        id.unwrap_or_else(|| self.settings.now().ai.usual)
    }

    fn begin(
        self: &Arc<Self>,
        ready: Ready,
        limits: Option<Limits>,
        role: AiRole,
        about: Option<Id>,
        strategy: Strategy,
        (message, by): (String, Speaker),
    ) -> Result<Id, Refusal> {
        let Strategy { version, text } = strategy;
        let usual = self.settings.now().ai.limits;
        let limits = limits.unwrap_or_else(|| ready.service.limits(&ready.model, usual));
        limits.check()?;
        let to = ready.to.clone();
        let mut going = None;
        self.change(|desk| {
            consent::require(self, desk.state(), &to)?;
            let id = desk.next_id(Kind::AiRun);
            let now = desk.journal().last_step();
            let new = Arc::new(Going {
                id: id.clone(),
                role,
                actor: Actor::Ai { run: id.to_string(), model: ready.model.clone() },
                to: to.clone(),
                run: Mutex::default(),
                ended: AtomicBool::new(false),
                handed: AtomicU64::new(now),
                leaving: AtomicBool::new(false),
                gone: AtomicBool::new(false),
            });
            self.ai.runs.enter(&new)?;
            let recorded = desk.record(&Actor::App, Command::AppRecord { what: "ai_run".into() }, None, |tx| {
                let id = tx.new_id(Kind::AiRun);
                tx.put(AiRun {
                    id: id.clone(),
                    role,
                    about: about.clone(),
                    provider: ready.service.name.clone(),
                    service: ready.service_id.clone(),
                    recipient: to.recipient.clone(),
                    address: to.address.clone(),
                    model: ready.model.clone(),
                    effort: ready.effort.clone(),
                    strategy: version.clone(),
                    state: AiState::Running,
                    usage: Usage::default(),
                    limit_usd: limits.usd,
                    limit_tokens: limits.tokens,
                    told: now,
                });
                let text = match role {
                    AiRole::Solver => text!(
                        "AI started: {} through {}, instructions {}", "KI gestartet: {} über {}, Anweisungen {}";
                        ready.model, ready.service.name, version
                    ),
                    AiRole::Reviewer => text!(
                        "Review by an AI started: {} through {}, instructions {}",
                        "Prüfung durch eine KI gestartet: {} über {}, Anweisungen {}";
                        ready.model, ready.service.name, version
                    ),
                };
                Ok(Done::with(text, vec![id]))
            });
            if recorded.is_err() {
                self.ai.runs.forget(&new);
            }
            // Everything up to now is the case as the AI finds it, not news.
            desk.guard().saw(id.as_str(), now);
            going = Some(new);
            recorded
        })?;
        let going = going.ok_or_else(not_running)?;
        let plan = Plan {
            model: ready.model,
            effort: ready.effort,
            system: text,
            strategy: version,
            limit_usd: limits.usd,
            limit_tokens: limits.tokens,
            // Nobody helps a reviewer.
            may_ask: role == AiRole::Solver,
        };
        self.launch(&going, |engine, host| engine.begin(ready.provider, plan, host, message, by));
        Ok(going.id.clone())
    }

    /// Lets a run go on from its transcript, with the same service or another one.
    pub fn ai_resume(self: &Arc<Self>, wanted: Resume) -> Result<Id, Refusal> {
        let id = wanted.run;
        let before = self.state()?.get::<AiRun>(&id).cloned().ok_or_else(|| Refusal::not_found(&id))?;
        if formula_file::is_asking(self) {
            return Err(formula_file::first_the_answer());
        }
        let service = wanted.service.unwrap_or_else(|| before.service.clone());
        let (model, effort) = if service == before.service {
            (wanted.model.or(Some(before.model.clone())), wanted.effort.or(before.effort.clone()))
        } else {
            (wanted.model, wanted.effort)
        };
        let ready = Ready::new(self, &service, model, effort)?;
        let limits = wanted.limits.unwrap_or(Limits {
            usd: before.limit_usd.filter(|_| ready.provider.knows_price(&ready.model)),
            tokens: before.limit_tokens,
        });
        limits.check()?;
        let used = &before.usage;
        let over = limits.tokens.is_some_and(|most| used.counted() >= most)
            || limits.usd.is_some_and(|most| used.cost_usd.is_some_and(|usd| usd >= most));
        if over {
            return Err(Refusal {
                code: "limit".into(),
                text: text!(
                    "The limit of this run is used up. Raise it to go on.",
                    "Die Grenze dieses Laufs ist verbraucht. Bitte erhöhe sie, um weiterzumachen."
                ),
            });
        }
        let to = ready.to.clone();
        let mut found = None;
        self.change(|desk| {
            consent::require(self, desk.state(), &to)?;
            let run = desk.state().get::<AiRun>(&id).cloned().ok_or_else(|| Refusal::not_found(&id))?;
            let new = Arc::new(Going {
                id: id.clone(),
                role: run.role,
                actor: Actor::Ai { run: id.to_string(), model: ready.model.clone() },
                to: to.clone(),
                run: Mutex::default(),
                ended: AtomicBool::new(false),
                handed: AtomicU64::new(run.told),
                leaving: AtomicBool::new(false),
                gone: AtomicBool::new(false),
            });
            self.ai.runs.enter(&new)?;
            let lines = desk.store().lines(id.as_str(), 0);
            let recorded = lines.map_err(Refusal::from).and_then(|lines| {
                let receipt = desk.record(&Actor::App, Command::AppRecord { what: "ai_run".into() }, None, |tx| {
                    let text = text!(
                        "AI goes on: {} through {}", "KI arbeitet weiter: {} über {}"; ready.model, ready.service.name
                    );
                    tx.put(AiRun {
                        provider: ready.service.name.clone(),
                        service: ready.service_id.clone(),
                        recipient: to.recipient.clone(),
                        address: to.address.clone(),
                        model: ready.model.clone(),
                        effort: ready.effort.clone(),
                        limit_usd: limits.usd,
                        limit_tokens: limits.tokens,
                        state: AiState::Running,
                        ..run.clone()
                    });
                    Ok(Done::with(text, vec![id.clone()]))
                })?;
                Ok((receipt, lines))
            });
            match recorded {
                Ok((receipt, lines)) => {
                    desk.guard().saw(id.as_str(), run.told);
                    found = Some((new, run, lines));
                    Ok(receipt)
                }
                Err(refusal) => {
                    self.ai.runs.forget(&new);
                    Err(refusal)
                }
            }
        })?;
        let (going, run, lines) = found.ok_or_else(not_running)?;
        let past = Past::read(lines.iter().map(|(_, line)| line.as_str()));
        let plan = Plan {
            model: ready.model,
            effort: ready.effort,
            // The instructions stay those the run was started with, also after an update of the app.
            system: past.system.clone().unwrap_or_else(|| match run.role {
                AiRole::Solver => strategy::solver(self.language(None)).text,
                AiRole::Reviewer => strategy::reviewer(self.language(None)).text,
            }),
            strategy: run.strategy,
            limit_usd: limits.usd,
            limit_tokens: limits.tokens,
            may_ask: run.role == AiRole::Solver,
        };
        self.launch(&going, |engine, host| engine.resume(ready.provider, plan, host, past, wanted.message));
        Ok(id)
    }

    fn launch(self: &Arc<Self>, going: &Arc<Going>, begin: impl FnOnce(&desk_ai::Engine, Host) -> Run) {
        let engine = match self.ai.engine() {
            Ok(engine) => engine,
            Err(refusal) => return going.note(self, &AiState::Failed { text: refusal.text }),
        };
        if going.is_leaving() {
            return;
        }
        let run = begin(&engine, host(self, going));
        {
            let mut place = lock(&going.run);
            if going.ended.load(Ordering::SeqCst) {
                return;
            }
            *place = Some(run.clone());
        }
        // Closing the project may have missed a run that was only about to begin.
        if going.is_leaving() {
            run.stop();
        }
    }

    fn at_work(&self) -> Result<Run, Refusal> {
        self.ai.runs.all().first().and_then(|g| g.run()).ok_or_else(not_running)
    }

    /// Holds the run before its next step.
    pub fn ai_pause(&self) -> Result<(), Refusal> {
        self.at_work().map(|run| run.pause())
    }
    pub fn ai_go_on(&self) -> Result<(), Refusal> {
        self.at_work().map(|run| run.go_on())
    }
    /// The person works by hand; the AI waits.
    pub fn ai_take_over(&self) -> Result<(), Refusal> {
        self.at_work().map(|run| run.take_over())
    }
    pub fn ai_hand_back(&self, note: Option<String>) -> Result<(), Refusal> {
        self.at_work().map(|run| run.hand_back(note))
    }
    /// A message to the AI, or the answer to its question.
    pub fn ai_say(&self, text: String) -> Result<(), Refusal> {
        if text.trim().is_empty() {
            return Err(Refusal::invalid(text!("The message is empty.", "Die Nachricht ist leer.")));
        }
        self.at_work().map(|run| run.say(text))
    }
    /// The answer to its wish to change what a person decided.
    pub fn ai_decide(&self, agree: bool, remark: Option<String>) -> Result<(), Refusal> {
        let remark = remark.filter(|r| !r.trim().is_empty());
        let verdict = if agree { Verdict::Agreed } else { Verdict::Declined(remark) };
        if self.at_work()?.decide(verdict) {
            return Ok(());
        }
        Err(Refusal::invalid(text!(
            "The AI does not wait for an agreement any more.",
            "Die KI wartet nicht mehr auf eine Zustimmung."
        )))
    }
    pub fn ai_stop(&self) -> Result<(), Refusal> {
        self.at_work().map(|run| run.stop())
    }

    pub fn ai_limits(self: &Arc<Self>, limits: Limits) -> Result<(), Refusal> {
        limits.check()?;
        let going = self.ai.runs.all().into_iter().next().ok_or_else(not_running)?;
        going.run().ok_or_else(not_running)?.set_limits(limits.usd, limits.tokens);
        record(self, &going.id, |run| {
            (run.limit_usd, run.limit_tokens) = (limits.usd, limits.tokens);
            Some(text!("Limits of the AI changed", "Grenzen der KI geändert"))
        })
    }

    pub fn ai_going(&self) -> Vec<Now> {
        let all = self.ai.runs.all();
        all.iter()
            .filter_map(|g| g.run().map(|run| Now { run: g.id.clone(), state: run.state(), usage: run.usage() }))
            .collect()
    }

    /// What was said in a run, after a line. The messages as sent to the service are left out: they repeat the rest.
    pub fn ai_transcript(&self, run: &Id, after: u64) -> Result<Vec<Said>, Refusal> {
        let lines = self.with_desk(|desk| Ok(desk.store().lines(run.as_str(), after)?))?;
        #[derive(Deserialize)]
        struct Place {
            #[serde(default)]
            after_step: u64,
        }
        let read = |(n, line): (u64, String)| {
            let record: Record = serde_json::from_str(&line).ok()?;
            let Place { after_step } = serde_json::from_str(&line).ok()?;
            (!matches!(record.line, Line::Message { .. })).then_some(Said { n, after_step, record })
        };
        Ok(lines.into_iter().filter_map(read).collect())
    }

    /// What an AI wanted of a tool and what it was told: by the name of the call, or by the step it led to.
    pub fn ai_call(&self, run: &Id, which: &WhichCall) -> Result<Option<Called>, Refusal> {
        let lines = self.ai_transcript(run, 0)?;
        let wanted = match which {
            WhichCall::Call(name) => Some(name.clone()),
            WhichCall::Step(step) => {
                self.with_desk(|desk| Ok(desk.journal().entry(*step).and_then(|e| call_of(&lines, e))))?
            }
        };
        let Some(wanted) = wanted else { return Ok(None) };
        let mut called = None;
        for said in lines {
            match said.record.line {
                Line::Call { call, tool, input } if call == wanted => {
                    called = Some(Called { call, tool, input, answer: None, pictures: Vec::new(), is_error: false });
                }
                Line::Result { call, text, images, is_error } if call == wanted => {
                    if let Some(called) = &mut called {
                        (called.answer, called.pictures, called.is_error) = (Some(text), images, is_error);
                    }
                }
                _ => {}
            }
        }
        Ok(called)
    }

    /// The instructions of a run as they were when it began, or those a new run would get.
    pub fn ai_instructions(
        &self,
        run: Option<&Id>,
        role: AiRole,
        said: Option<Language>,
    ) -> Result<Instructions, Refusal> {
        let language = self.language(said);
        let now = |role| match role {
            AiRole::Solver => strategy::solver(language),
            AiRole::Reviewer => strategy::reviewer(language),
        };
        let Some(id) = run else {
            let Strategy { version, text } = now(role);
            return Ok(Instructions { role, version, text, model: None, is_current: true });
        };
        let run = self.state()?.get::<AiRun>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
        let begun = self.ai_transcript(id, 0)?.into_iter().find_map(|s| match s.record.line {
            Line::Start { system, .. } => Some(system),
            _ => None,
        });
        let current = now(run.role);
        let is_current = run.strategy == current.version;
        let text = begun.or(is_current.then_some(current.text)).ok_or_else(|| Refusal {
            code: "missing".into(),
            text: text!(
                "The instructions of this run are not kept in the project.",
                "Die Anweisungen dieses Laufs sind im Projekt nicht aufgehoben."
            ),
        })?;
        Ok(Instructions { role: run.role, version: run.strategy, text, model: Some(run.model), is_current })
    }

    /// Ends runs whose agreement was taken back.
    pub(crate) fn ai_follow(&self) {
        let going = self.ai.runs.all();
        if going.is_empty() {
            return;
        }
        let Ok(state) = self.state() else { return };
        for g in going {
            let Some(run) = g.run() else { continue };
            if !consent::may_send(self, &state, &g.to) {
                run.stop();
                continue;
            }
            // A question in words often asks for a step in the app. Whoever takes it has answered.
            run.done_instead(|| g.news(self));
            run.changed();
        }
    }

    /// Ends all runs because their project is closed. They can go on when it is opened again.
    pub(crate) fn ai_leave(&self) {
        let going = self.ai.runs.all();
        let stopped: Vec<Run> = going
            .iter()
            .filter_map(|g| {
                g.leaving.store(true, Ordering::SeqCst);
                g.run()
            })
            .collect();
        stopped.iter().for_each(Run::stop);
        for run in &stopped {
            run.wait(FAREWELL);
        }
        self.ai.runs.wait_until_settled();
        for g in &going {
            g.gone.store(true, Ordering::SeqCst);
            // Whoever is writing for this run at this moment has the project; after that nobody will.
            let _ = self.with_desk(|desk| {
                desk.guard().leave(g.id.as_str());
                Ok(())
            });
            self.ai.runs.forget(g);
        }
    }

    /// Runs that were going on when the app ended without saying goodbye.
    pub(crate) fn ai_settle(self: &Arc<Self>) {
        let Ok(state) = self.state() else { return };
        for run in state.all::<AiRun>().filter(|r| r.state.is_live()) {
            let lines = self.with_desk(|desk| Ok(desk.store().lines(run.id.as_str(), 0)?)).unwrap_or_default();
            let used = Past::read(lines.iter().map(|(_, line)| line.as_str())).usage;
            let marked = record(self, &run.id, |run| {
                run.state = AiState::Interrupted;
                if used.requests >= run.usage.requests {
                    run.usage = used;
                }
                Some(text!(
                    "The app ended during an AI run; it can go on",
                    "Die App wurde während eines KI-Laufs beendet; er lässt sich fortsetzen"
                ))
            });
            // A damaged project is open for reading only.
            if marked.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Lines of a transcript: the last step at that moment, and what is in the line.
    fn lines(all: &[(u64, Value)]) -> Vec<Said> {
        let line = |(n, (after_step, line)): (usize, &(u64, Value))| {
            let mut line = line.clone();
            line["at"] = json!("2026-12-28T12:00:00Z");
            Said { n: n as u64, after_step: *after_step, record: serde_json::from_value(line).unwrap() }
        };
        all.iter().enumerate().map(line).collect()
    }
    fn call(name: &str, tool: &str, why: &str) -> Value {
        json!({ "line": "call", "call": name, "tool": tool, "input": { "text": "x", "why": why } })
    }
    fn result(name: &str) -> Value {
        json!({ "line": "result", "call": name, "text": "", "images": [], "is_error": false })
    }
    fn note(step: u64, why: &str) -> Entry {
        serde_json::from_value(json!({
            "step": step, "at": "2026-12-28T12:00:00Z", "actor": { "who": "ai", "run": "ai1", "model": "m" }, "kind": { "kind": "do" },
            "command": { "cmd": "notes.add", "args": { "about": null, "text": "x" } }, "why": why,
            "text": { "en": "", "de": "" }, "changes": []
        }))
        .unwrap()
    }

    #[test]
    fn a_step_finds_its_call_even_if_several_were_under_way() {
        // Asked for one after the other, answered in the order in which they were carried out.
        let in_turn = lines(&[
            (4, call("a", "notes_add", "w")),
            (5, result("a")),
            (5, call("b", "notes_add", "w")),
            (6, result("b")),
            (6, call("c", "notes_add", "w")),
        ]);
        let found = |all: &[Said], step, why| call_of(all, &note(step, why));
        assert_eq!(found(&in_turn, 5, "w").as_deref(), Some("a"));
        assert_eq!(found(&in_turn, 6, "w").as_deref(), Some("b"));
        assert_eq!(found(&in_turn, 7, "w").as_deref(), Some("c"), "not answered yet");
        assert_eq!(found(&in_turn, 4, "w"), None);

        // All asked for at once, carried out in another order; only the reason tells them apart.
        let at_once = lines(&[
            (4, call("a", "notes_add", "one")),
            (4, call("b", "notes.add", "two")),
            (4, call("d", "case_look", "two")),
            (6, result("d")),
            (6, result("a")),
            (6, result("b")),
        ]);
        assert_eq!(found(&at_once, 5, "two").as_deref(), Some("b"));
        assert_eq!(found(&at_once, 6, "one").as_deref(), Some("a"));
    }
}
