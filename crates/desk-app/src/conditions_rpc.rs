//! Questions about the conditions of the search. None of them changes the project.

use crate::app::App;
use crate::rpc::{Reply, give, take};
use crate::{conditions, engines, fragments};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{FragmentAtom, FragmentBond};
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
    "fragments.blocks",
    "fragments.block",
    "fragments.read",
    "fragments.arrange",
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
        "fragments.blocks" => give(fragments::blocks(app)),
        "fragments.block" => {
            #[derive(Deserialize)]
            struct P {
                key: String,
            }
            give(fragments::block(app, &take::<P>(params)?.key)?)
        }
        "fragments.read" => {
            #[derive(Deserialize)]
            struct P {
                text: String,
            }
            give(fragments::read(app, &take::<P>(params)?.text)?)
        }
        "fragments.arrange" => {
            #[derive(Deserialize)]
            struct P {
                atoms: Vec<FragmentAtom>,
                bonds: Vec<FragmentBond>,
            }
            let mut p: P = take(params)?;
            fragments::arrange(app, &mut p.atoms, &p.bonds);
            give(p.atoms)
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
