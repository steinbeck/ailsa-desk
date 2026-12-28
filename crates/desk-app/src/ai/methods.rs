//! The methods about AI that the interface can call. A key goes in and never comes out.

use super::access::Keep;
use super::consent;
use super::runs::{Look, Resume, Start, WhichCall};
use super::services::{self, Limits};
use crate::app::App;
use crate::rpc::{Reply, give, take};
use desk_core::exec::Refusal;
use desk_core::model::{AiRole, Id};
use desk_core::text::Language;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub fn knows(method: &str) -> bool {
    method.starts_with("ai.")
}

pub fn handle(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
    #[derive(Deserialize)]
    struct Which {
        service: String,
    }
    #[derive(Deserialize)]
    struct Name {
        name: String,
    }
    #[derive(Deserialize)]
    struct Words {
        text: String,
    }
    #[derive(Deserialize)]
    struct Note {
        #[serde(default)]
        note: Option<String>,
    }
    #[derive(Deserialize)]
    struct Decision {
        agree: bool,
        #[serde(default)]
        remark: Option<String>,
    }
    #[derive(Deserialize)]
    struct Lines {
        run: Id,
        #[serde(default)]
        after: u64,
    }
    #[derive(Deserialize)]
    struct Asked {
        service: String,
        #[serde(default)]
        model: Option<String>,
    }
    #[derive(Deserialize)]
    struct Model {
        service: String,
        model: String,
    }
    match method {
        "ai.check" => return give(app.ai_check(&take::<Which>(params)?.service)?),
        "ai.try" => {
            let p: Model = take(params)?;
            return give(app.ai_try(&p.service, &p.model)?);
        }
        "ai.service.set" => return give(app.ai_keep(take::<Keep>(params)?)?),
        "ai.service.remove" => return give(app.ai_remove(&take::<Which>(params)?.service)?),
        "ai.key.set" => {
            // Read by hand, so that no complaint about the form of the request can quote the key.
            let part = |name: &str| params.get(name).and_then(Value::as_str).unwrap_or_default();
            return give(app.ai_key_set(part("service"), part("key"))?);
        }
        "ai.key.remove" => return give(app.ai_key_remove(&take::<Which>(params)?.service)?),
        "ai.services" => return give(services::offered(app)),
        "ai.needs" => {
            let p: Asked = take(params)?;
            return give(consent::needs(app, &p.service, p.model.as_deref())?);
        }
        "ai.start" => return give(json!({ "run": app.ai_start(take::<Start>(params)?)? })),
        "ai.resume" => return give(json!({ "run": app.ai_resume(take::<Resume>(params)?)? })),
        "ai.review" => return give(json!({ "run": app.ai_review(take::<Look>(params)?)? })),
        "ai.going" => return give(app.ai_going()),
        "ai.visitors" => return give(app.ai_visitors()),
        "ai.visitor.decline" => app.ai_decline(&take::<Name>(params)?.name),
        "ai.outside" => return give(app.ai_outside()),
        "ai.transcript" => {
            let p: Lines = take(params)?;
            return give(app.ai_transcript(&p.run, p.after)?);
        }
        "ai.call" => {
            #[derive(Deserialize)]
            struct P {
                run: Id,
                #[serde(flatten)]
                which: WhichCall,
            }
            let p: P = take(params)?;
            return give(app.ai_call(&p.run, &p.which)?);
        }
        "ai.instructions" => {
            #[derive(Deserialize)]
            struct P {
                #[serde(default)]
                run: Option<Id>,
                #[serde(default)]
                role: Option<AiRole>,
                #[serde(default)]
                language: Option<Language>,
            }
            let p: P = take(params)?;
            return give(app.ai_instructions(p.run.as_ref(), p.role.unwrap_or(AiRole::Solver), p.language)?);
        }
        "ai.pause" => app.ai_pause()?,
        "ai.go_on" => app.ai_go_on()?,
        "ai.take_over" => app.ai_take_over()?,
        "ai.hand_back" => app.ai_hand_back(take::<Note>(params)?.note)?,
        "ai.say" => app.ai_say(take::<Words>(params)?.text)?,
        "ai.decide" => {
            let p: Decision = take(params)?;
            app.ai_decide(p.agree, p.remark)?;
        }
        "ai.limits" => app.ai_limits(take::<Limits>(params)?)?,
        "ai.stop" => app.ai_stop()?,
        _ => return Err(crate::rpc::unknown(method)),
    }
    give(Value::Null)
}
