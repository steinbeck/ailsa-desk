//! The methods the interface can call. See `docs/dev/protocol.md`.

use crate::app::{App, Event, no_project};
use crate::candidates::{self, CandidateList};
use crate::checks;
use crate::conclude;
use crate::insight;
use crate::output;
use crate::picture::{self, PictureWish};
use crate::search::{CANDIDATES, Live, LiveState, StoredCandidates};
use crate::workspace::Agreed;
use crate::{diagnostics, settings};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::journal::Entry;
use desk_core::model::named::Named;
use desk_core::model::{Actor, EngineRun, Entity, Id, SearchOutcome};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use ts_rs::TS;

pub enum Reply {
    Json(Value),
    /// Description and raw little-endian numbers.
    Data(Value, Vec<u8>),
}

/// What the interface shows of a project; sent once, then kept up to date by the committed changes.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Snapshot {
    /// Name and place of the user's file and whether it is up to date.
    pub saved: crate::workspace::Saved,
    pub entities: Vec<Arc<Entity>>,
    #[ts(type = "number")]
    pub step: u64,
    pub undo: Option<Text>,
    pub redo: Option<Text>,
    /// Set if the project was put together from a damaged file and has no name of its own yet: what could be saved.
    pub damage: Option<Text>,
    pub live: Option<Live>,
}

/// A line of the record, without the entity changes.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Step {
    #[ts(type = "number")]
    pub step: u64,
    pub at: String,
    pub actor: Actor,
    pub kind: desk_core::journal::EntryKind,
    pub command: String,
    pub why: Option<String>,
    pub text: Text,
    /// Entities touched.
    pub about: Vec<Id>,
}

impl From<&Entry> for Step {
    fn from(e: &Entry) -> Self {
        Self {
            step: e.step,
            at: e.at.clone(),
            actor: e.actor.clone(),
            kind: e.kind,
            command: e.command.name().to_owned(),
            why: e.why.clone(),
            text: e.text.clone(),
            about: e.changes.iter().map(|c| c.id.clone()).collect(),
        }
    }
}

/// Which result is meant.
#[derive(Deserialize)]
struct Which {
    /// Id of a run; without it the search that follows every change.
    #[serde(default)]
    run: Option<Id>,
    #[serde(default)]
    most: Option<usize>,
}

struct Found {
    state: Arc<State>,
    outcome: SearchOutcome,
    stored: Arc<StoredCandidates>,
    ranked: Arc<CandidateList>,
}

fn result_of(app: &App, which: Which) -> Result<Found, Refusal> {
    let state = app.state()?;
    let most = which.most.unwrap_or(24).min(200);
    let Some(id) = which.run else {
        let (live, stored) = app.live.now().ok_or_else(no_result)?;
        let LiveState::Done { outcome, .. } = live.state else { return Err(no_result()) };
        let ranked = candidates::list(app, &live.problem, &stored, &state, most)?;
        return Ok(Found { state, outcome, stored, ranked });
    };
    let outcome = state.get::<EngineRun>(&id).ok_or_else(|| Refusal::not_found(&id))?.outcome;
    let bytes = app.with_desk(|desk| Ok(desk.store().artefact(id.as_str(), CANDIDATES)?))?;
    let stored: StoredCandidates = serde_json::from_slice(&bytes.ok_or_else(no_result)?).map_err(|_| no_result())?;
    let ranked = candidates::list(app, id.as_str(), &stored, &state, most)?;
    Ok(Found { state, outcome, stored: Arc::new(stored), ranked })
}

/// What a conclusion on a candidate could say; from the search it rests on, or from the one that follows every change.
pub(crate) fn draft(app: &App, key: Option<&str>, run: Option<Id>) -> Result<conclude::Draft, Refusal> {
    let run = run.or(conclude::current_run(&*app.state()?, key.is_some()));
    let found = result_of(app, Which { run: run.clone(), most: Some(checks::LOOKED_AT) })?;
    // From here on by its full name, so that nobody has to ask again which one is meant.
    let known = key.map(|name| candidates::find(&found.ranked.items, name)).transpose()?.flatten().map(Named::name);
    let key = known.as_deref().or(key);
    let result = checks::Result { outcome: found.outcome, stored: &found.stored, ranked: &found.ranked, about: key };
    Ok(conclude::draft(app, &found.state, &result, key, run))
}

pub(crate) fn take<T: DeserializeOwned>(params: Value) -> Result<T, Refusal> {
    serde_json::from_value(params).map_err(|e| Refusal {
        code: "bad_request".into(),
        text: text!("The request does not make sense ({}).", "Die Anfrage ergibt keinen Sinn ({})."; e.to_string()),
    })
}

pub(crate) fn give(value: impl Serialize) -> Result<Reply, Refusal> {
    serde_json::to_value(value).map(Reply::Json).map_err(|e| Refusal {
        code: "internal".into(),
        text: text!("Internal error ({}).", "Interner Fehler ({})."; e.to_string()),
    })
}

/// Methods that change the project; they are carried out one after another in the order of their arrival.
pub fn is_change(method: &str) -> bool {
    matches!(
        method,
        "run" | "undo" | "redo" | "withdraw" | "example.open" | "settings.set" | "live.switch" | "stability.start"
    ) || method.starts_with("project.")
}

pub fn handle(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
    let given = diagnostics::given(&params);
    let reply = carry_out(app, method, params);
    if let Err(refusal) = &reply
        && !diagnostics::is_ordinary(refusal)
    {
        diagnostics::note(app, method, &refusal.code, &refusal.text.en, &given);
    }
    reply
}

fn carry_out(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
    #[derive(Deserialize)]
    struct PathParam {
        path: PathBuf,
    }
    #[derive(Deserialize)]
    struct RunParams {
        command: Command,
        #[serde(default)]
        why: Option<String>,
    }
    let human = Actor::Human;
    match method {
        "hello" => give(json!({
            "app": env!("CARGO_PKG_VERSION"),
            "lsd": app.places.lsd.is_some(),
            "surge": app.places.surge.is_some(),
            "chem": app.chem.is_ready(),
        })),
        "project.new" => {
            app.new_project()?;
            give(app.saved())
        }
        "project.open" => {
            app.open_project(&take::<PathParam>(params)?.path)?;
            give(Value::Null)
        }
        "project.save" => {
            let agreed: Agreed = if params.is_null() { Agreed::default() } else { take(params)? };
            if agreed.protected {
                app.write_over_protection()
            } else {
                app.write_through()
            }
            give(app.saved())
        }
        "project.save_as" => {
            app.save_as_agreed(&take::<PathParam>(params.clone())?.path, take(params)?)?;
            give(app.saved())
        }
        "project.resume" => {
            app.resume(&take::<PathParam>(params)?.path)?;
            give(app.saved())
        }
        "project.forget_unsaved" => {
            app.forget_unsaved(&take::<PathParam>(params)?.path);
            give(Value::Null)
        }
        "project.forget_recent" => {
            app.forget_recent(&take::<PathParam>(params)?.path);
            give(Value::Null)
        }
        "projects" => give(json!({ "recent": app.recent(), "unsaved": app.unsaved() })),
        "project.save_copy" => {
            app.save_copy_agreed(&take::<PathParam>(params.clone())?.path, take(params)?)?;
            give(Value::Null)
        }
        "project.save_clean" => give(output::clean::save(app, &take::<PathParam>(params)?.path)?),
        // Nothing if the app was started without its package, as during development.
        "about.licences" => {
            let bytes = app.licences.get().and_then(|file| std::fs::read(file).ok());
            give(bytes.and_then(|b| serde_json::from_slice::<Value>(&b).ok()))
        }
        "diagnostics.report" => {
            #[derive(Deserialize)]
            struct P {
                #[serde(default)]
                window: std::collections::BTreeMap<String, String>,
            }
            give(diagnostics::report(app, &take::<P>(params)?.window))
        }
        "diagnostics.note" => {
            #[derive(Deserialize)]
            struct P {
                text: String,
            }
            diagnostics::note(app, "interface", "error", &take::<P>(params)?.text, &[]);
            give(Value::Null)
        }
        "project.close" => {
            app.finish();
            app.tell(Event::ProjectChanged);
            give(Value::Null)
        }
        "snapshot" => {
            let live = app.live.state();
            let snapshot = app.with_desk(|desk| {
                Ok(Snapshot {
                    saved: app.saved(),
                    entities: desk.state().entities().cloned().collect(),
                    step: desk.journal().last_step(),
                    undo: desk.journal().next_undo().map(|e| e.text.clone()),
                    redo: desk.journal().next_redo().map(|e| e.text.clone()),
                    damage: app.mended(),
                    live,
                })
            })?;
            give(snapshot)
        }
        "run" => {
            let p: RunParams = take(params)?;
            let receipt = app.run(&human, p.command, p.why)?;
            give(json!({ "step": receipt.step, "text": receipt.text, "created": receipt.created }))
        }
        "undo" => {
            let receipt = app.change(|desk| desk.undo(&human))?;
            give(json!({ "step": receipt.step, "text": receipt.text }))
        }
        "redo" => {
            let receipt = app.change(|desk| desk.redo(&human))?;
            give(json!({ "step": receipt.step, "text": receipt.text }))
        }
        "withdraw" => {
            #[derive(Deserialize)]
            struct P {
                step: u64,
            }
            let p: P = take(params)?;
            let receipt = app.change(|desk| desk.withdraw(&human, p.step))?;
            give(json!({ "step": receipt.step, "text": receipt.text }))
        }
        "journal" => {
            #[derive(Deserialize)]
            struct P {
                #[serde(default)]
                after: u64,
                #[serde(default)]
                limit: Option<usize>,
            }
            let p: P = take(params)?;
            let steps: Vec<Step> = app.with_desk(|desk| {
                let from = usize::try_from(p.after).unwrap_or(usize::MAX);
                Ok(desk.journal().entries().iter().skip(from).take(p.limit.unwrap_or(5000)).map(Step::from).collect())
            })?;
            give(steps)
        }
        "journal.about" => {
            #[derive(Deserialize)]
            struct P {
                ids: Vec<Id>,
            }
            let p: P = take(params)?;
            give(app.with_desk(|desk| Ok(desk.journal().about(&p.ids)))?)
        }
        "journal.entry" => {
            #[derive(Deserialize)]
            struct P {
                step: u64,
            }
            let p: P = take(params)?;
            give(app.with_desk(|desk| Ok(desk.journal().entry(p.step).cloned()))?)
        }
        "journal.state" => {
            #[derive(Deserialize)]
            struct P {
                after: u64,
            }
            let state = app.state_after(Some(take::<P>(params)?.after))?;
            give(state.entities().cloned().collect::<Vec<_>>())
        }
        "live.switch" => {
            #[derive(Deserialize)]
            struct P {
                on: bool,
            }
            let on = take::<P>(params)?.on;
            give(settings::set(app, &json!({ "live": { "on": on } }))?)
        }
        "live.once" => {
            app.live.once(app);
            give(Value::Null)
        }
        "settings.get" => give(app.settings.now()),
        "settings.set" => give(settings::set(app, &params)?),
        "candidates" => give(&*result_of(app, take(params)?)?.ranked),
        "checks" => {
            let which: Which = take(params)?;
            let found = result_of(app, Which { most: Some(checks::LOOKED_AT), ..which })?;
            let result =
                checks::Result { outcome: found.outcome, stored: &found.stored, ranked: &found.ranked, about: None };
            give(checks::list(app, &found.state, &result))
        }
        "conclusion.changed" => give(output::signals::entries_then(app)?.map(|(step, _)| step)),
        "conclusion.draft" => {
            #[derive(Deserialize)]
            struct P {
                #[serde(default)]
                key: Option<String>,
                #[serde(default)]
                run: Option<Id>,
            }
            let p: P = take(params)?;
            give(draft(app, p.key.as_deref(), p.run)?)
        }
        "what_if" => {
            #[derive(Deserialize)]
            struct P {
                links: Vec<Id>,
            }
            give(insight::what_if(app, &*app.state()?, &take::<P>(params)?.links)?)
        }
        "signals.outside" => give(crate::propose::outside(app)?),
        "atoms.insight" => give(crate::propose::insight(app)?),
        "blame" => give(insight::blame(app, &*app.state()?)?),
        "rounds" => give(crate::rounds::list(app)?),
        "compare" => {
            #[derive(Deserialize)]
            struct P {
                shown: Vec<crate::compare::Shown>,
            }
            let p: P = take(params)?;
            give(crate::compare::side_by_side(app, &*app.state()?, &p.shown)?)
        }
        "shared" => give(crate::compare::shared(app, &*app.state()?)?),
        "stability" => give(crate::stability::look(app, &*app.state()?)?),
        "stability.start" => {
            crate::stability::start(app, &human)?;
            give(Value::Null)
        }
        "idea" => give(crate::idea::test(app, &*app.state()?, &take(params)?)?),
        "example.open" => {
            let example = app.places.example.clone().ok_or_else(|| Refusal {
                code: "missing".into(),
                text: text!("The example is not installed.", "Das Beispiel ist nicht installiert."),
            })?;
            let command = Command::DataImport { paths: vec![example.to_string_lossy().into_owned()] };
            let receipt = app.run(&human, command, None)?;
            give(json!({ "step": receipt.step, "text": receipt.text, "created": receipt.created }))
        }
        "spectrum.data" => {
            let p: crate::spectra_rpc::SpectrumAfter = take(params)?;
            let (head, bytes) = app.spectrum_data_after(p.after, &p.spectrum)?;
            Ok(Reply::Data(head, bytes))
        }
        "picture" => {
            #[derive(Deserialize)]
            struct P {
                wish: PictureWish,
                /// `png` or `svg`.
                format: String,
            }
            let p: P = take(params)?;
            let picture = picture::draw(app, &p.wish)?;
            let head =
                json!({ "width": picture.drawing.width, "height": picture.drawing.height, "text": picture.text });
            let bytes = if p.format == "svg" { picture.drawing.svg.into_bytes() } else { picture.png(u32::MAX)? };
            Ok(Reply::Data(head, bytes))
        }
        "report" => give(output::report::report(app)?.0),
        "report.html" => {
            #[derive(Deserialize)]
            struct P {
                language: desk_core::text::Language,
                #[serde(default)]
                paper: output::html::Paper,
            }
            let p: P = take(params)?;
            give(json!({ "html": output::html::document(app, p.language, p.paper)? }))
        }
        "engine.record" => {
            #[derive(Deserialize)]
            struct P {
                #[serde(default)]
                run: Option<Id>,
            }
            give(output::engine::record(app, take::<P>(params)?.run.as_ref())?)
        }
        "journal_text" => {
            #[derive(Deserialize)]
            struct P {
                style: output::journal::Style,
                #[serde(default)]
                positions: bool,
            }
            let p: P = take(params)?;
            let case = output::signals::gather(app, None, output::signals::FOR_REPORT)?;
            give(output::journal::journal_text(&case, p.style, p.positions))
        }
        "export" => {
            #[derive(Deserialize)]
            struct P {
                path: PathBuf,
                export: output::Export,
            }
            let p: P = take(params)?;
            give(output::save(app, &p.export, &p.path)?)
        }
        "record.structure" => give(output::original::from_file(app, &*app.state()?)?),
        "formula.offers" => give(crate::formula_file::offers(app, &*app.state()?)?),
        "import.report" => {
            #[derive(Deserialize)]
            struct P {
                source: Id,
            }
            give(app.import_report(&take::<P>(params)?.source)?)
        }
        "job.cancel" => {
            #[derive(Deserialize)]
            struct P {
                job: u64,
            }
            app.cancel_job(take::<P>(params)?.job);
            give(Value::Null)
        }
        _ if crate::conditions_rpc::knows(method) => crate::conditions_rpc::handle(app, method, params),
        _ if crate::spectra_rpc::knows(method) => crate::spectra_rpc::handle(app, method, params),
        _ if crate::ai::methods::knows(method) => crate::ai::methods::handle(app, method, params),
        _ if method.starts_with("lookup.") => crate::lookup::handle(app, method, params),
        _ => Err(unknown(method)),
    }
}

pub(crate) fn unknown(method: &str) -> Refusal {
    Refusal {
        code: "unknown_method".into(),
        text: text!("There is no method “{}”.", "Es gibt keine Methode „{}“."; method),
    }
}

fn no_result() -> Refusal {
    let mut refusal = no_project();
    refusal.code = "no_result".into();
    refusal.text = text!("There is no result yet.", "Es gibt noch kein Ergebnis.");
    refusal
}
