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
            // points of width 1/SW per stored value, needed only if the width is not given
            let share =
                if i == last { if direct_is_real { 0.5 } else { 1.0 } } else { points / axis.size.max(1) as f64 };
            of(axis, points, share)
        })
        .collect()
}

fn of(axis: &Axis, points: f64, share: f64) -> Result<Resolution> {
    let width = axis.width_hz.filter(|w| w.is_finite() && *w > 0.0).unwrap_or(share / axis.step.abs().max(1e-12));
    if points <= 0.0 {
        return Err(Error::Empty);
    }
    let hz = width / points;
    let ppm = axis.reference_mhz.filter(|f| f.is_finite() && *f > 0.0).map(|f| hz / f);
    Ok(Resolution { points, seconds: 1.0 / hz, hz, ppm })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use spectro_io::{Block, Experiment, Unit};

    #[test]
    fn rows_are_counted_as_the_encoding_says() {
        // the HMBC of an ordinary natural product: 128 signals over 16778.5 Hz at 75.47 MHz, 2048 complex points
        for (encoding, points, ppm) in
            [(Encoding2D::Qf, 128.0, 1.737), (Encoding2D::EchoAntiecho, 64.0, 3.474), (Encoding2D::Tppi, 64.0, 3.474)]
        {
            let mut f1 = Axis::new(128, Domain::Time, Unit::Seconds, 0.0, 1e-4);
            (f1.encoding, f1.width_hz, f1.reference_mhz) = (Some(encoding), Some(16778.5), Some(75.4677));
            let mut f2 = Axis::new(2048, Domain::Time, Unit::Seconds, 0.0, 1.0 / 3001.2);
            f2.group_delay = Some(68.0);
            let block = Block::complex(vec![0.0; 128 * 2048], vec![0.0; 128 * 2048]);
            let found = measured(&Dataset::new(vec![f1, f2], block, Experiment::unknown())).unwrap();
            assert_eq!(found[0].points, points);
            assert!((found[0].ppm.unwrap() - ppm).abs() < 1e-3, "{found:?}");
            assert!((found[1].hz - 3001.2 / 1980.0).abs() < 1e-6 && found[1].ppm.is_none());
        }
    }
}
