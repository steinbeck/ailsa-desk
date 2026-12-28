//! Areas under a 1D spectrum.

use crate::error::{Error, Result};
use crate::slices::index_range;
use crate::stats::finite;
use serde::{Deserialize, Serialize};
use spectro_io::{Dataset, Domain};

/// What is taken for zero below the curve.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "correction", rename_all = "snake_case")]
pub enum Correction {
    #[default]
    None,
    /// A straight line, `offset` at the high-ppm end of the range and changing by `slope` until the other end; both in
    /// units of the data.
    Line { offset: f64, slope: f64 },
    /// A straight line through the mean of the outermost twentieth of the points on each side.
    Ends,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Integral {
    /// Area in units of the data times axis units (ppm); does not depend on zero filling.
    pub area: f64,
    /// The straight line that was subtracted, as in [`Correction::Line`].
    pub offset: f64,
    pub slope: f64,
    /// Running area from the high-ppm end, one value per point, for drawing. The last one equals `area`.
    pub curve: Vec<f64>,
    /// Index of the first point of the curve on the axis of the spectrum.
    pub first: usize,
}

/// Integral between two positions, in any order.
pub fn integrate(data: &Dataset, from: f64, to: f64, correction: Correction) -> Result<Integral> {
    let [axis] = data.axes.as_slice() else { return Err(Error::Dimensions(data.axes.len())) };
    if axis.domain != Domain::Frequency {
        return Err(Error::NotFrequency);
    }
    if data.block.re.len() != axis.size {
        return Err(Error::Inconsistent);
    }
    let (first, last) = index_range(axis, from, to)?;
    let values = &data.block.re[first..last];
    let n = values.len();
    let mean = |v: &[f64]| v.iter().map(|x| finite(*x)).sum::<f64>() / v.len().max(1) as f64;
    let (offset, slope) = match correction {
        Correction::None => (0.0, 0.0),
        Correction::Line { offset, slope } => (finite(offset), finite(slope)),
        Correction::Ends => {
            let k = (n / 20).max(1);
            let (left, right) = (mean(&values[..k]), mean(&values[n - k..]));
            // the means belong to the middle of each group of points
            let distance = (n - k).max(1) as f64;
            let per_point = if n > k { (right - left) / distance } else { 0.0 };
            let offset = left - per_point * (k - 1) as f64 / 2.0;
            (offset, per_point * (n - 1) as f64)
        }
    };
    let step = axis.step.abs();
    let span = (n.max(2) - 1) as f64;
    let mut sum = 0.0;
    let curve: Vec<f64> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            sum += (finite(*v) - offset - slope * i as f64 / span) * step;
            sum
        })
        .collect();
    Ok(Integral { area: sum, offset, slope, curve, first })
}
