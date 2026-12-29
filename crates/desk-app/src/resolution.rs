//! What a measurement can tell apart, as opposed to how finely its matrix is drawn.

use crate::app::App;
use crate::preview;
use desk_core::exec::Refusal;
use desk_core::model::{Id, Spectrum};
use desk_core::state::State;
use serde::Serialize;
use ts_rs::TS;

/// One dimension, slowest first.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Resolved {
    pub nucleus: Option<String>,
    /// Independent points that were measured.
    pub points: f64,
    /// Distance of two independent points.
    pub hz: f64,
    pub ppm: Option<f64>,
    /// Points of the spectrum in use, and their distance on the axis.
    #[ts(type = "number")]
    pub drawn: usize,
    pub drawn_ppm: f64,
}

/// Resolution of each dimension from the raw data; none if the folder holds no raw data to tell it by.
pub fn of(app: &App, state: &State, id: &Id) -> Result<Option<Vec<Resolved>>, Refusal> {
    let spectrum = state.get::<Spectrum>(id).ok_or_else(|| Refusal::not_found(id))?;
    // The rows of a series are spectra of their own: nothing has to be told apart along them.
    if !spectrum.versions.iter().any(|v| v.raw) || spectrum.axes.iter().any(|a| a.unit == "row") {
        return Ok(None);
    }
    let raw = preview::raw_of(app, spectrum)?.1;
    let Ok(measured) = spectro_dsp::resolution::measured(&raw) else { return Ok(None) };
    let list = measured.iter().zip(&spectrum.axes).map(|(m, axis)| Resolved {
        nucleus: axis.nucleus.clone(),
        points: m.points,
        hz: m.hz,
        ppm: m.ppm,
        drawn: axis.size,
        drawn_ppm: (axis.last - axis.first).abs() / axis.size.saturating_sub(1).max(1) as f64,
    });
    Ok(Some(list.collect()))
}
