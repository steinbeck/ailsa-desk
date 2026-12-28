//! Questions about spectra the interface can ask. None of them changes the project.

use crate::app::App;
use crate::preview::{self, Want};
use crate::rpc::{Reply, give, take};
use desk_core::exec::Refusal;
use desk_core::model::{Id, Recipe};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

const METHODS: &[&str] =
    &["spectrum.preview", "spectrum.suggest", "reference.signals", "peaks.preview", "spectrum.resolution"];

pub fn knows(method: &str) -> bool {
    METHODS.contains(&method)
}

pub fn handle(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
    match method {
        "spectrum.preview" => {
            #[derive(Deserialize)]
            struct P {
                spectrum: Id,
                recipe: Recipe,
                want: Want,
            }
            let p: P = take(params)?;
            let (head, bytes) = preview::preview(app, &p.spectrum, &p.recipe, &p.want)?;
            Ok(Reply::Data(head, bytes))
        }
        "spectrum.resolution" => {
            #[derive(Deserialize)]
            struct P {
                spectrum: Id,
            }
            give(crate::resolution::of(app, &take::<P>(params)?.spectrum)?)
        }
        "peaks.preview" => {
            #[derive(Deserialize)]
            struct P {
                spectrum: Id,
                min_snr: f64,
                #[serde(default)]
                region: Option<desk_core::command::Region>,
            }
            let p: P = take(params)?;
            give(crate::measure::find(app, &p.spectrum, p.min_snr, p.region.as_ref())?.2)
        }
        "reference.signals" => {
            #[derive(Deserialize)]
            struct P {
                nucleus: String,
            }
            let solvent = app.state()?.sample().solvent;
            give(crate::solvents::references(solvent.as_deref(), &take::<P>(params)?.nucleus))
        }
        _ => {
            #[derive(Deserialize)]
            struct P {
                spectrum: Id,
                /// With settings only their phases are determined anew.
                #[serde(default)]
                recipe: Option<Recipe>,
            }
            let p: P = take(params)?;
            give(preview::suggest(app, &p.spectrum, p.recipe.as_ref())?)
        }
    }
}
