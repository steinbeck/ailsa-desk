//! The methods the interface can call. See `docs/dev/protocol.md`.

use crate::app::{App, no_project};
use crate::candidates;
use crate::output;
use crate::picture::{self, PictureWish};
use crate::search::{CANDIDATES, Live, StoredCandidates};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::journal::Entry;
use desk_core::model::{Actor, Entity, Id};
use desk_core::problem_of::pose;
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
    /// Set if the file is damaged and can only be read.
    pub damage: Option<String>,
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

fn take<T: DeserializeOwned>(params: Value) -> Result<T, Refusal> {
    serde_json::from_value(params).map_err(|e| Refusal {
        code: "bad_request".into(),
        text: text!("The request does not make sense: {}.", "Die Anfrage ergibt keinen Sinn: {}."; e),
    })
}

fn give(value: impl Serialize) -> Result<Reply, Refusal> {
    serde_json::to_value(value)
        .map(Reply::Json)
        .map_err(|e| Refusal { code: "internal".into(), text: text!("Internal error: {}.", "Interner Fehler: {}."; e) })
}

/// Methods that change the project; they are carried out one after another in the order of their arrival.
pub fn is_change(method: &str) -> bool {
    matches!(method, "run" | "undo" | "redo" | "withdraw" | "example.open") || method.starts_with("project.")
}

pub fn handle(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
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
        "project.save_as" => {
            app.save_as(&take::<PathParam>(params)?.path)?;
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
        "projects" => give(json!({ "recent": app.recent(), "unsaved": app.unsaved() })),
        "project.save_copy" => {
            app.save_copy(&take::<PathParam>(params)?.path)?;
            give(Value::Null)
        }
        "project.close" => {
            app.finish();
            give(Value::Null)
        }
        "snapshot" => {
            let live = app.live.now().map(|(live, _)| live);
            let snapshot = app.with_desk(|desk| {
                Ok(Snapshot {
                    saved: app.saved(),
                    entities: desk.state().entities().cloned().collect(),
                    step: desk.journal().last_step(),
                    undo: desk.journal().next_undo().map(|e| e.text.clone()),
                    redo: desk.journal().next_redo().map(|e| e.text.clone()),
                    damage: desk.damage().map(str::to_owned),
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
        "live.switch" => {
            #[derive(Deserialize)]
            struct P {
                on: bool,
            }
            app.live.switch(app, take::<P>(params)?.on);
            give(Value::Null)
        }
        "candidates" => {
            #[derive(Deserialize)]
            struct P {
                /// Id of a run; without it the search that follows every change.
                #[serde(default)]
                run: Option<Id>,
                #[serde(default)]
                most: Option<usize>,
            }
            let p: P = take(params)?;
            let state = app.state()?;
            let most = p.most.unwrap_or(24).min(200);
            let list = match p.run {
                None => {
                    let (live, stored) = app.live.now().ok_or_else(no_result)?;
                    candidates::list(app, &live.problem, &stored, &state, most)?
                }
                Some(run) => {
                    let bytes = app.with_desk(|desk| Ok(desk.store().artefact(run.as_str(), CANDIDATES)?))?;
                    let stored: StoredCandidates =
                        serde_json::from_slice(&bytes.ok_or_else(no_result)?).map_err(|_| no_result())?;
                    candidates::list(app, run.as_str(), &stored, &state, most)?
                }
            };
            give(&*list)
        }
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
            #[derive(Deserialize)]
            struct P {
                spectrum: Id,
            }
            let (head, bytes) = app.spectrum_data(&take::<P>(params)?.spectrum)?;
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
        "engine.record" => {
            #[derive(Deserialize)]
            struct P {
                run: Id,
            }
            give(output::engine::record(app, &take::<P>(params)?.run)?)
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
            output::save(app, &p.export, &p.path)?;
            give(Value::Null)
        }
        "import.report" => {
            #[derive(Deserialize)]
            struct P {
                source: Id,
            }
            give(app.import_report(&take::<P>(params)?.source)?)
        }
        "lsd.input" => {
            let state = app.state()?;
            let posed = pose(&state);
            let settings = state.search();
            let combinations = posed.problem.combinations(settings.max_combinations as usize);
            let input = combinations
                .list
                .first()
                .map(|c| case_engine::lsd::write(&posed.problem, &c.assignment, settings.max_solutions));
            give(json!({
                "atoms": posed.atoms,
                "input": input,
                "combinations": combinations.list.iter().map(|c| &c.choices).collect::<Vec<_>>(),
                "skipped": combinations.skipped,
                "manual": settings.manual_lsd,
            }))
        }
        "job.cancel" => {
            #[derive(Deserialize)]
            struct P {
                job: u64,
            }
            app.cancel_job(take::<P>(params)?.job);
            give(Value::Null)
        }
        _ => Err(Refusal {
            code: "unknown_method".into(),
            text: text!("There is no method “{}”.", "Es gibt keine Methode „{}“."; method),
        }),
    }
}

fn no_result() -> Refusal {
    let mut refusal = no_project();
    refusal.code = "no_result".into();
    refusal.text = text!("There is no result yet.", "Es gibt noch kein Ergebnis.");
    refusal
}
