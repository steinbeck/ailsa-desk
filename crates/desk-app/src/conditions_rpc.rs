//! Questions about the conditions of the search. None of them changes the project.

use crate::app::App;
use crate::rpc::{Reply, give, take};
use crate::{conditions, engines};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

const METHODS: &[&str] = &[
    "search.settings",
    "engines",
    "isomers",
    "conditions.list",
    "conditions",
    "conditions.try",
    "engine.input",
    "lsd.check",
    "lsd.save",
];

pub fn knows(method: &str) -> bool {
    METHODS.contains(&method)
}

pub fn handle(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
    let state = app.state()?;
    match method {
        // Also those nobody has changed yet.
        "search.settings" => give(state.search()),
        "engines" => give(engines::list(app, &state)),
        "isomers" => give(engines::isomers(app, &state)?),
        "conditions.list" => give(conditions::list(&state)),
        "conditions" => give(conditions::carried(app, &state)?),
        "conditions.try" => {
            #[derive(Deserialize)]
            struct P {
                command: Command,
            }
            give(conditions::attempt(app, &take::<P>(params)?.command)?)
        }
        "engine.input" => {
            #[derive(Deserialize)]
            struct P {
                /// Which combination of the open alternatives, from 0.
                #[serde(default)]
                combination: usize,
            }
            give(conditions::input(app, &state, take::<P>(params)?.combination))
        }
        "lsd.check" => {
            #[derive(Deserialize)]
            struct P {
                text: String,
            }
            give(conditions::look_at(app, &state, &take::<P>(params)?.text))
        }
        _ => {
            #[derive(Deserialize)]
            struct P {
                path: PathBuf,
                text: String,
                #[serde(default)]
                combination: usize,
            }
            let p: P = take(params)?;
            let files = conditions::input(app, &state, p.combination).files;
            conditions::save(&p.path, &p.text, &files)?;
            give(Value::Null)
        }
    }
}
