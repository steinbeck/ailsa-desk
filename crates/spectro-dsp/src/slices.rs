//! 1D spectra taken out of a matrix.

use crate::error::{Error, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spectro_io::{Axis, Block, Dataset, Domain};

/// How values are combined along the dimension that disappears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    /// Highest value.
    Maximum,
    /// Lowest value.
    Minimum,
    /// Value furthest from zero, with its sign.
    Largest,
    /// Sum of all values.
    Sum,
}

pub(crate) fn matrix_axes(data: &Dataset) -> Result<(&Axis, &Axis)> {
    let [f1, f2] = data.axes.as_slice() else { return Err(Error::Dimensions(data.axes.len())) };
    if f1.domain != Domain::Frequency || f2.domain != Domain::Frequency {
        return Err(Error::NotFrequency);
    }
    if f1.size == 0 || f2.size == 0 {
        return Err(Error::Empty);
    }
    if data.block.re.len() != f1.size * f2.size {
        return Err(Error::Inconsistent);
    }
    Ok((f1, f2))
}

/// Nearest point to a position, or none if it lies outside.
pub fn nearest(axis: &Axis, position: f64) -> Option<usize> {
    let i = axis.index(position).round();
    (i >= 0.0 && i < axis.size as f64).then_some(i as usize)
}

fn line(data: &Dataset, axis: &Axis, re: Vec<f64>, remark: String) -> Dataset {
    let mut remarks = data.remarks.clone();
    remarks.push(remark);
    Dataset { remarks, ..Dataset::new(vec![axis.clone()], Block::real(re), data.experiment.clone()) }
}

/// The row at a position of the indirect dimension (a 1H trace at a carbon shift).
pub fn row(data: &Dataset, position: f64) -> Result<Dataset> {
    let (f1, f2) = matrix_axes(data)?;
    let i = nearest(f1, position).ok_or(Error::OutOfRange)?;
    let values = data.block.re[i * f2.size..(i + 1) * f2.size].to_vec();
    Ok(line(data, f2, values, format!("Row at {:.3}", f1.value(i as f64))))
}

/// The column at a position of the direct dimension (a 13C trace at a proton shift).
pub fn column(data: &Dataset, position: f64) -> Result<Dataset> {
    let (f1, f2) = matrix_axes(data)?;
    let j = nearest(f2, position).ok_or(Error::OutOfRange)?;
    let values = data.block.re[j..].iter().step_by(f2.size).copied().collect();
    Ok(line(data, f1, values, format!("Column at {:.3}", f2.value(j as f64))))
}

/// Projection onto one axis: `onto` 0 keeps the indirect, 1 the direct dimension. `range` limits the other one.
pub fn projection(data: &Dataset, onto: usize, how: Projection, range: Option<(f64, f64)>) -> Result<Dataset> {
    let (f1, f2) = matrix_axes(data)?;
    let (kept, gone) = match onto {
        0 => (f1, f2),
        1 => (f2, f1),
        n => return Err(Error::Setting(format!("a matrix has no axis {n}"))),
    };
    let (from, to) = match range {
        None => (0, gone.size),
        Some((a, b)) => index_range(gone, a, b)?,
    };
    let start = match how {
        Projection::Maximum => f64::NEG_INFINITY,
        Projection::Minimum => f64::INFINITY,
        Projection::Largest | Projection::Sum => 0.0,
    };
    let join = |a: f64, b: f64| match how {
        Projection::Maximum => a.max(b),
        Projection::Minimum => a.min(b),
        Projection::Largest => {
            if b.abs() > a.abs() {
                b
            } else {
                a
            }
        }
        Projection::Sum => a + if b.is_finite() { b } else { 0.0 },
    };
    let n2 = f2.size;
    let mut values: Vec<f64> = if onto == 0 {
        data.block.re.par_chunks(n2).map(|r| r[from..to].iter().fold(start, |a, b| join(a, *b))).collect()
    } else {
        data.block.re[from * n2..to * n2]
            .par_chunks(n2)
            .fold(
                || vec![start; n2],
                |mut acc, row| {
                    acc.iter_mut().zip(row).for_each(|(a, b)| *a = join(*a, *b));
                    acc
                },
            )
            .reduce(
                || vec![start; n2],
                |mut a, b| {
                    a.iter_mut().zip(b).for_each(|(a, b)| *a = join(*a, b));
                    a
                },
            )
    };
    // only values that are not numbers were found
    values.iter_mut().filter(|v| !v.is_finite()).for_each(|v| *v = 0.0);
    Ok(line(data, kept, values, "Projection".into()))
}

/// Half-open range of indices between two positions in any order.
pub(crate) fn index_range(axis: &Axis, a: f64, b: f64) -> Result<(usize, usize)> {
    let (p, q) = (axis.index(a), axis.index(b));
    if !p.is_finite() || !q.is_finite() || axis.size == 0 {
        return Err(Error::OutOfRange);
    }
    let (low, high) = (p.min(q).ceil().max(0.0), p.max(q).floor().min(axis.size as f64 - 1.0));
    if low > high { Err(Error::OutOfRange) } else { Ok((low as usize, high as usize + 1)) }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use spectro_io::{Experiment, Unit};

    /// Three rows at 30, 20, 10 ppm and four columns at 4, 3, 2, 1 ppm.
    fn matrix() -> Dataset {
        let axis = |size, first, step| Axis::new(size, Domain::Frequency, Unit::Ppm, first, step);
        let values = vec![1.0, 2.0, 3.0, 4.0, 5.0, -9.0, 7.0, 8.0, f64::NAN, 1.0, 0.0, -1.0];
        Dataset::new(vec![axis(3, 30.0, -10.0), axis(4, 4.0, -1.0)], Block::real(values), Experiment::unknown())
    }

    #[test]
    fn rows_and_columns() {
        let r = row(&matrix(), 21.0).unwrap();
        assert_eq!((r.block.re.as_slice(), r.axes[0].first), (&[5.0, -9.0, 7.0, 8.0][..], 4.0));
        let c = column(&matrix(), 2.9).unwrap();
        assert_eq!((c.block.re.as_slice(), c.axes[0].first), (&[2.0, -9.0, 1.0][..], 30.0));
        assert_eq!(row(&matrix(), 36.0), Err(Error::OutOfRange));
    }

    #[test]
    fn projections() {
        let of = |onto, how, range| projection(&matrix(), onto, how, range).unwrap().block.re;
        assert_eq!(of(1, Projection::Maximum, None), [5.0, 2.0, 7.0, 8.0]);
        assert_eq!(of(1, Projection::Largest, None), [5.0, -9.0, 7.0, 8.0]);
        assert_eq!(of(0, Projection::Minimum, None), [1.0, -9.0, -1.0]);
        assert_eq!(of(0, Projection::Sum, None), [10.0, 11.0, 0.0]);
        // only the columns at 3 and 2 ppm
        assert_eq!(of(0, Projection::Maximum, Some((1.6, 3.2))), [3.0, 7.0, 1.0]);
    }
}
