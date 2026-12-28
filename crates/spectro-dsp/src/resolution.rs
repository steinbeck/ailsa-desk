//! What the measurement can resolve, as opposed to how finely the matrix is drawn.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use spectro_io::{Axis, Dataset, Domain, Encoding2D};

/// Real resolution of one dimension of raw data.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Resolution {
    /// Independent complex points that were measured.
    pub points: f64,
    /// Length of the signal in seconds.
    pub seconds: f64,
    /// Distance of two independent points, 1/seconds.
    pub hz: f64,
    /// The same in ppm, if the axis has a reference frequency.
    pub ppm: Option<f64>,
}

/// Resolution of each dimension of raw data, slowest first.
///
/// A matrix with 1024 rows from 128 signals has 1024 rows on the screen but resolves no more than 128 points do. Pairs of
/// signals (States, echo/antiecho) and real points (TPPI) give half as many independent points as signals.
pub fn measured(raw: &Dataset) -> Result<Vec<Resolution>> {
    let last = raw.axes.len().checked_sub(1).ok_or(Error::Empty)?;
    let direct_is_real = raw.block.im.is_none();
    raw.axes
        .iter()
        .enumerate()
        .map(|(i, axis)| {
            if axis.domain != Domain::Time {
                return Err(Error::NotTime);
            }
            let points = if i == last {
                let taken = axis.size as f64 * if direct_is_real { 0.5 } else { 1.0 };
                taken - axis.group_delay.filter(|d| d.is_finite() && *d > 0.0 && *d < taken).unwrap_or(0.0)
            } else {
                axis.size as f64
                    * match axis.encoding {
                        None | Some(Encoding2D::Qf) => 1.0,
                        Some(_) => 0.5,
                    }
            };
            of(axis, points)
        })
        .collect()
}

fn of(axis: &Axis, points: f64) -> Result<Resolution> {
    let width = axis.width_hz.filter(|w| w.is_finite() && *w > 0.0).unwrap_or(1.0 / axis.step.abs().max(1e-12));
    if points <= 0.0 {
        return Err(Error::Empty);
    }
    let hz = width / points;
    let ppm = axis.reference_mhz.filter(|f| f.is_finite() && *f > 0.0).map(|f| hz / f);
    Ok(Resolution { points, seconds: 1.0 / hz, hz, ppm })
}
