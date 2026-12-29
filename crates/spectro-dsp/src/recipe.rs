//! Settings for the way from raw data to a spectrum. Names and meaning are those of the app.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use spectro_io::{Axis, Dataset, Domain, Encoding2D, ExperimentKind, Unit};

/// Weighting of the signal before the transform. `t` is the time since the start of the signal, `AQ` its length.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Window {
    #[default]
    None,
    /// `exp(-pi hz t)`; broadens each line by `hz`. Bruker `EM` with `LB`.
    Exponential { hz: f64 },
    /// Lorentz-to-Gauss, `exp(-pi lb t + pi lb t² / (2 gb AQ))`. `lb` is negative and removes that much Lorentzian width,
    /// `gb` (0 to 1) is the position of the maximum as a fraction of the acquisition time. Bruker `GM` with `LB`, `GB`.
    /// A positive `lb` leaves the exponential alone.
    Gaussian { lb: f64, gb: f64 },
    /// `sin((pi - f) t / AQ + f)` with `f = pi / ssb`; `ssb` below 2 is the unshifted bell. Bruker `SINE` with `SSB`.
    Sine { ssb: f64 },
    /// Square of the above. Bruker `QSINE`.
    SineSquared { ssb: f64 },
}

/// Removal of an uneven baseline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Baseline {
    #[default]
    None,
    /// Polynomial through the regions without signal, which are found automatically.
    Polynomial { order: u8 },
    /// Asymmetrically reweighted penalised least squares. `stiffness` is the weight of the smoothness on a spectrum
    /// condensed to [`crate::baseline::SMOOTH_POINTS`] points; 1e4 follows broad humps, 1e6 is a good start, 1e8 is almost a parabola.
    Smooth { stiffness: f64 },
}

/// Settings of one dimension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DimRecipe {
    #[serde(default)]
    pub window: Window,
    /// Points after zero filling. 0 chooses the next power of two that at least doubles the measured points.
    #[serde(default)]
    pub size: usize,
    /// Degrees.
    #[serde(default)]
    pub phase0: f64,
    /// Degrees over the whole axis.
    #[serde(default)]
    pub phase1: f64,
    /// Position of the pivot as a fraction of the axis, 0 (high ppm) to 1.
    #[serde(default)]
    pub pivot: f64,
    /// Show the magnitude over this dimension instead of the phased real part.
    #[serde(default)]
    pub magnitude: bool,
    /// Factor for the first point. None chooses: 1 where the receiver filter delays the signal or the first point was
    /// taken half a step late (phase1 near ±180), else 0.5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_point: Option<f64>,
    /// Use only so many recorded points (direct) or signals (indirect) from the start. None uses all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<usize>,
    /// Continue the signal by linear prediction to so many recorded signals. Only for the indirect dimension; the real resolution stays
    /// what was measured, see [`crate::resolution`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predict: Option<usize>,
    /// Mirror the frequency axis, for data whose indirect dimension runs the other way than its encoding says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
}

impl Default for DimRecipe {
    fn default() -> Self {
        Self {
            window: Window::None,
            size: 0,
            phase0: 0.0,
            phase1: 0.0,
            pivot: 0.0,
            magnitude: false,
            first_point: None,
            points: None,
            predict: None,
            reverse: false,
        }
    }
}

/// All steps from raw data to a spectrum, one list per dimension, slowest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub dims: Vec<DimRecipe>,
    #[serde(default)]
    pub baseline: Baseline,
}

impl DimRecipe {
    pub(crate) fn check(&self) -> Result<()> {
        let finite = |name: &str, v: f64| {
            if v.is_finite() { Ok(()) } else { Err(Error::Setting(format!("{name} is not a number"))) }
        };
        finite("phase0", self.phase0)?;
        finite("phase1", self.phase1)?;
        finite("pivot", self.pivot)?;
        finite("first_point", self.first_point.unwrap_or(0.0))?;
        match self.window {
            Window::None => {}
            Window::Exponential { hz } => finite("line broadening", hz)?,
            Window::Gaussian { lb, gb } => {
                finite("lb", lb)?;
                finite("gb", gb)?;
                if !(0.0..=1.0).contains(&gb) {
                    return Err(Error::Setting("gb must lie between 0 and 1".into()));
                }
            }
            Window::Sine { ssb } | Window::SineSquared { ssb } => {
                finite("ssb", ssb)?;
                if ssb < 0.0 {
                    return Err(Error::Setting("ssb must not be negative".into()));
                }
            }
        }
        if self.size == 1 {
            return Err(Error::Setting("a spectrum needs at least 2 points".into()));
        }
        Ok(())
    }
}

/// Settings for the signal of a single spectrum.
fn single(axis: &Axis) -> DimRecipe {
    let hz = match axis.nucleus.as_deref() {
        // Without a width nobody knows how many Hz that would be.
        _ if axis.unit == Unit::Points && axis.width_hz.is_none() => 0.0,
        Some("1H") | Some("19F") => 0.3,
        Some(_) => 1.0,
        None => 0.0,
    };
    let window = if hz > 0.0 { Window::Exponential { hz } } else { Window::None };
    DimRecipe { window, ..DimRecipe::default() }
}

impl Recipe {
    /// Usual settings for the kind of measurement. Phases stay 0; see [`crate::autophase`].
    ///
    /// Data without sign discrimination in the indirect dimension and HMBC become magnitude spectra, everything else stays
    /// phase-sensitive. Linear prediction is not part of the suggestion, see [`Recipe::with_prediction`].
    pub fn suggest(data: &Dataset) -> Result<Self> {
        let Some(direct) = data.axes.last() else { return Err(Error::Empty) };
        if direct.domain != Domain::Time {
            return Err(Error::NotTime);
        }
        let kind = data.experiment.kind;
        match data.axes.as_slice() {
            [_] => Ok(Self { dims: vec![single(direct)], baseline: Baseline::Polynomial { order: 5 } }),
            // Single spectra side by side.
            [rows, _] if rows.unit == Unit::Rows => {
                let dims = vec![DimRecipe { window: Window::None, ..DimRecipe::default() }, single(direct)];
                Ok(Self { dims, baseline: Baseline::Polynomial { order: 5 } })
            }
            [indirect, _] => {
                let quadrature = !matches!(indirect.encoding, None | Some(Encoding2D::Qf));
                let hmbc = kind == ExperimentKind::Hmbc;
                let f2 = if quadrature && !hmbc {
                    DimRecipe { window: Window::SineSquared { ssb: 2.0 }, ..DimRecipe::default() }
                } else {
                    DimRecipe { window: Window::Sine { ssb: 0.0 }, magnitude: true, ..DimRecipe::default() }
                };
                let f1 = if quadrature {
                    DimRecipe { window: Window::SineSquared { ssb: 2.0 }, ..DimRecipe::default() }
                } else {
                    DimRecipe { window: Window::Sine { ssb: 0.0 }, magnitude: true, ..DimRecipe::default() }
                };
                Ok(Self { dims: vec![f1, f2], baseline: Baseline::None })
            }
            other => Err(Error::Dimensions(other.len())),
        }
    }

    /// Doubles the signals of the indirect dimension by linear prediction, as the standard settings of the spectrometers do.
    /// Whoever keeps recipes must keep [`DimRecipe::predict`] too, or the spectrum cannot be made again.
    pub fn with_prediction(mut self, data: &Dataset) -> Self {
        if let ([indirect, _], Some(first)) = (data.axes.as_slice(), self.dims.first_mut())
            && indirect.size >= 32
        {
            first.predict = Some(2 * indirect.size);
        }
        self
    }
}
