//! Questions about spectra the interface can ask. None of them changes the project.

use crate::app::App;
use crate::preview::{self, Want};
use crate::rpc::{Reply, give, take};
use desk_core::exec::Refusal;
use desk_core::model::{Id, Recipe};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

const METHODS: &[&str] = &[
    "spectrum.preview",
    "spectrum.suggest",
    "spectrum.resolution",
    "spectrum.scans",
    "spectra.words",
    "reference.signals",
    "peaks.preview",
    "formula.suggest",
    "formula.ions",
    "hints",
];

/// A spectrum as it is, or as it was after an earlier step.
#[derive(Deserialize)]
pub struct SpectrumAfter {
    pub spectrum: Id,
    #[serde(default)]
    pub after: Option<u64>,
}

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
            let p: SpectrumAfter = take(params)?;
            give(crate::resolution::of(app, &*app.state_after(p.after)?, &p.spectrum)?)
        }
        "spectrum.scans" => {
            let p: SpectrumAfter = take(params)?;
            give(crate::masses::scans(app, &*app.state_after(p.after)?, &p.spectrum)?)
        }
        "spectra.words" => {
            #[derive(Default, Deserialize)]
            struct P {
                #[serde(default)]
                after: Option<u64>,
            }
            let p: P = if params.is_null() { P::default() } else { take(params)? };
            give(crate::spectra::words(&*app.state_after(p.after)?))
        }
        "formula.ions" => give(case_engine::mass::Ion::COMMON),
        "formula.suggest" => {
            #[derive(Deserialize)]
            struct P {
                mz: f64,
                ion: String,
                tolerance_ppm: f64,
                #[serde(default)]
                elements: Option<Vec<crate::masses::Element>>,
                #[serde(default)]
                most: Option<usize>,
            }
            let p: P = take(params)?;
            give(crate::masses::formulas(p.mz, &p.ion, p.tolerance_ppm, p.elements, p.most.unwrap_or(200))?)
        }
        "hints" => {
            #[derive(Default, Deserialize)]
            struct P {
                #[serde(default)]
                after: Option<u64>,
            }
            let p: P = if params.is_null() { P::default() } else { take(params)? };
            give(crate::hints::of(&*app.state_after(p.after)?))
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
