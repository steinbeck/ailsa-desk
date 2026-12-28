//! Areas under a 1D spectrum.

use crate::error::{Error, Result};
use crate::noise::Noise;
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

/// Part of an area that a line below it has to make up before it counts.
const WORTH_IT: f64 = 0.05;

/// One end of a stretch.
struct Side {
    /// Where the curve is lowest there, in points, and its height above the noise.
    at: (f64, f64),
    /// Mean height of the end itself.
    end: f64,
    /// The curve goes on at about the same height.
    even: bool,
    /// It comes down to less than half.
    falls: bool,
}

/// The straight line a signal stands on where the spectrum is not at zero: on the foot of a solvent line or on a baseline that
/// rolls. None where there is no such thing, or where it makes no difference.
///
/// A limit may also lie on the flank of the signal itself or in the valley before the next one. That is told apart by what lies
/// beside the stretch: a foot goes on evenly on at least one side and falls on neither; beside a signal without one the curve comes
/// down.
pub fn foot(data: &Dataset, from: f64, to: f64, noise: Noise) -> Result<Option<Correction>> {
    let plain = integrate(data, from, to, Correction::None)?;
    let values: Vec<f64> = data.block.re.iter().map(|v| finite(*v) - noise.offset).collect();
    let (first, n) = (plain.first, plain.curve.len());
    let k = (n / 20).max(1);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let least = 4.0 * noise.sigma / (k as f64).sqrt();
    // half a stretch beside it, in pieces as long as the ends
    let beside = (n / 2).max(4 * k);
    let pieces = |a: usize, b: usize| -> Vec<(f64, f64)> {
        let part = values.get(a..b.min(values.len())).unwrap_or_default();
        part.chunks_exact(k).enumerate().map(|(i, p)| (a as f64 + (i as f64 + 0.5) * k as f64, mean(p))).collect()
    };
    let side = |end: Vec<(f64, f64)>, beside: Vec<(f64, f64)>| -> Side {
        let here = end.first().copied().unwrap_or_default();
        let (low, high) = beside.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v.1), b.max(v.1)));
        if here.1 < 0.0 {
            // no signal pulls the curve below zero
            return Side { at: here, end: here.1, even: here.1 < -least, falls: false };
        }
        let falls = here.1 > least && low <= 0.5 * here.1;
        let even = here.1 > least && !beside.is_empty() && !falls && high < 2.0 * here.1;
        // where the limits are narrow, the feet of the signal itself still lie on the end; a little further out they do not
        let close = beside.into_iter().filter(|p| (p.0 - here.0).abs() <= 0.3 * n as f64);
        let lowest = close.chain([here]).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or(here);
        Side { at: lowest, end: here.1, even, falls }
    };
    let left = side(pieces(first, first + k), pieces(first.saturating_sub(beside), first));
    let right = side(pieces(first + n - k, first + n), pieces(first + n, first + n + beside));
    if !(left.even || right.even) || left.falls || right.falls {
        return Ok(None);
    }
    let per_point = (right.at.1 - left.at.1) / (right.at.0 - left.at.0).max(1.0);
    let at = |i: usize| left.at.1 + per_point * (i as f64 + 0.5 - left.at.0);
    // the curve is bent more often than not; the line must not lie above it
    let (start, end) = (at(first).min(left.end), at(first + n - 1).min(right.end));
    let line = Correction::Line { offset: start + noise.offset, slope: end - start };
    let below = plain.area - integrate(data, from, to, line)?.area;
    Ok((below.abs() > WORTH_IT * plain.area.abs()).then_some(line))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::peaks::tests::lines;

    #[test]
    fn area_of_a_line_on_a_slope() {
        // a Lorentzian line of height h and width w has the area h w pi / 2; 1 Hz are 1/300 ppm
        let mut data = lines("1H", 5.0, 6000, 0.0, &[(4.0, 1000.0, 2.0)]);
        let exact = 1000.0 * 2.0 / 300.0 * std::f64::consts::FRAC_PI_2;
        let plain = integrate(&data, 4.5, 3.5, Correction::None).unwrap();
        // the feet beyond 150 Hz hold 0.4 %
        assert!((plain.area / exact - 0.996).abs() < 0.002, "{} {exact}", plain.area);
        assert_eq!(plain.curve.last(), Some(&plain.area));
        assert_eq!(integrate(&data, 3.5, 4.5, Correction::None).unwrap().area, plain.area);

        let n = data.block.re.len();
        data.block.re.iter_mut().enumerate().for_each(|(i, v)| *v += 30.0 - 20.0 * i as f64 / n as f64);
        let ends = integrate(&data, 4.5, 3.5, Correction::Ends).unwrap();
        assert!((ends.area / exact - 0.99).abs() < 0.01, "{} {exact}", ends.area);
        // the same line given by hand
        let line = Correction::Line { offset: ends.offset, slope: ends.slope };
        let by_hand = integrate(&data, 4.5, 3.5, line).unwrap();
        assert!((by_hand.area - ends.area).abs() < 1e-9 * exact);
        assert!((ends.slope + 10.0).abs() < 1.0, "{}", ends.slope);
    }

    #[test]
    fn a_range_beside_the_spectrum_is_an_error() {
        let data = lines("1H", 5.0, 100, 1.0, &[]);
        assert_eq!(integrate(&data, 9.0, 8.0, Correction::None), Err(Error::OutOfRange));
    }

    /// Ratio of two equal doublets, one on the foot of a large line.
    #[test]
    fn a_foot_is_taken_off_and_a_flank_is_not() {
        let noise = Noise { sigma: 1.0, offset: 0.0 };
        let measure = |data: &Dataset, from: f64, to: f64| {
            let line = foot(data, from, to, noise).unwrap();
            (integrate(data, from, to, line.unwrap_or_default()).unwrap().area, line.is_some())
        };
        // 4.3 and 3.3 ppm, water at 4.7 ppm
        let pair = |at: f64| [(at + 0.01, 1000.0, 1.0), (at - 0.01, 1000.0, 1.0)];
        let mut all = [pair(4.3), pair(3.3)].concat();
        all.push((4.7, 5e5, 6.0));
        let data = lines("1H", 5.0, 6000, 1.0, &all);
        let ((near, found), (far, _)) = (measure(&data, 4.33, 4.27), measure(&data, 3.33, 3.27));
        assert!(found);
        let plain = integrate(&data, 4.33, 4.27, Correction::None).unwrap().area;
        assert!(plain / far > 2.0, "{plain} {far}: the example is too easy");
        // the foot is bent, the line is not
        assert!((near / far - 1.0).abs() < 0.07, "{near} {far}");
        // narrow limits, on which the feet of the lines still lie
        let ((near, found), (far, _)) = (measure(&data, 4.317, 4.283), measure(&data, 3.317, 3.283));
        assert!(found && (near / far - 1.0).abs() < 0.07, "{near} {far}");

        // two broad lines: the valley between them is even, but on the other side the curve comes down
        let data = lines("1H", 5.0, 6000, 1.0, &[(4.0, 1000.0, 7.0), (3.85, 1000.0, 7.0)]);
        assert_eq!(foot(&data, 4.04, 3.96, noise).unwrap(), None);

        // limits on the flanks of a signal, and in the valley between two
        let data = lines("1H", 5.0, 6000, 1.0, &[(4.0, 1000.0, 3.0), (3.97, 1000.0, 3.0)]);
        for (from, to) in [(4.012, 3.985), (4.1, 3.985), (4.02, 3.95), (4.3, 3.7), (4.005, 3.995)] {
            assert_eq!(foot(&data, from, to, noise).unwrap(), None, "{from} to {to}");
        }

        // a baseline below zero
        let mut data = lines("1H", 5.0, 6000, 1.0, &pair(4.0));
        let exact = measure(&data, 4.1, 3.9).0;
        data.block.re.iter_mut().for_each(|v| *v -= 30.0);
        let (area, found) = measure(&data, 4.1, 3.9);
        assert!(found && (area / exact - 1.0).abs() < 0.03, "{area} {exact}");
    }
}
