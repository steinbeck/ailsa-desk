//! Peaks of a 1D spectrum.
//!
//! Every maximum above the threshold is reported. What looks like the foot of a large line, a shoulder or a 13C satellite says so in
//! its hints and stays in the list: whether it counts is for people or the AI to decide.

use crate::error::{Error, Result};
use crate::noise::{self, Noise};
use crate::slices::index_range;
use crate::stats::{finite, parabola};
use serde::{Deserialize, Serialize};
use spectro_io::{Axis, Dataset, Domain, Unit};

/// Which way lines may point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    #[default]
    Both,
    Positive,
    Negative,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeakOptions {
    /// Smallest height in standard deviations of the noise.
    pub min_snr: f64,
    /// How far a maximum must rise above the higher of the valleys beside it, in standard deviations of the noise.
    pub min_rise: f64,
    pub sign: Sign,
    /// Only between these positions.
    pub range: Option<(f64, f64)>,
    /// Keep only so many, the highest.
    pub limit: usize,
    /// Noise to compare with; measured if none is given.
    pub noise: Option<Noise>,
}

impl Default for PeakOptions {
    fn default() -> Self {
        Self { min_snr: 6.0, min_rise: 6.0, sign: Sign::Both, range: None, limit: 2000, noise: None }
    }
}

/// Reasons to look twice at a peak.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "hint", rename_all = "snake_case")]
pub enum Hint {
    /// Sits on the foot of a much larger line at `of`. `share` is the part of its height a Lorentzian line of the measured
    /// width would reach there.
    Foot { of: f64, share: f64 },
    /// Not separated from a larger neighbour at `of`.
    Shoulder { of: f64 },
    /// Position and height fit a 13C satellite of the 1H line at `of`. `paired`: the partner on the other side is there too;
    /// if not, its place is covered by a larger signal.
    CarbonSatellite { of: f64, j_hz: f64, paired: bool },
    /// At the very end of the spectrum, where filters and folded lines show up.
    Edge,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Peak1d {
    /// Position in axis units (ppm), interpolated between points.
    pub position: f64,
    /// The same as a fractional index.
    pub index: f64,
    /// Interpolated height with sign, in units of the data.
    pub height: f64,
    pub snr: f64,
    /// Full width at half height; none if the line is not separated enough to measure it.
    pub width_hz: Option<f64>,
    pub hints: Vec<Hint>,
}

/// Hertz per point of an axis.
pub(crate) fn hertz_per_point(axis: &Axis) -> f64 {
    match (axis.unit, axis.reference_mhz) {
        (Unit::Ppm, Some(f)) if f > 0.0 => axis.step.abs() * f,
        _ => axis.step.abs(),
    }
}

/// A maximum of a series, before it gets a position in ppm.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Top {
    pub index: f64,
    pub height: f64,
    /// Points at half height; none if not measurable.
    pub width: Option<f64>,
    /// Highest valley between this and any higher neighbour, as a fraction of the height.
    pub valley: f64,
}

/// Maxima of `y` that reach `least` and rise by `rise` above the higher valley beside them.
pub(crate) fn maxima(y: &[f64], least: f64, rise: f64) -> Vec<Top> {
    let n = y.len();
    let mut found = Vec::new();
    let mut i = 1;
    while i + 1 < n {
        let top = y[i];
        if !(top >= least && top > y[i - 1]) {
            i += 1;
            continue;
        }
        // several equal points on top count as one
        let mut end = i;
        while end + 1 < n && y[end + 1] == top {
            end += 1;
        }
        if end + 1 >= n || y[end + 1] > top {
            i = end + 1;
            continue;
        }
        let (left_valley, left_end) = descend(y[..i].iter().rev(), top);
        let (right_valley, right_end) = descend(y[end + 1..].iter(), top);
        // beside the highest line there is no higher neighbour, then the deepest point counts
        let valley = match (left_end, right_end) {
            (true, false) => right_valley,
            (false, true) => left_valley,
            _ => left_valley.max(right_valley),
        };
        if top - valley >= rise {
            let (offset, height) = if end == i { parabola(y[i - 1], y[i], y[i + 1]) } else { (0.0, top) };
            let index = (i + end) as f64 / 2.0 + offset;
            let half = height / 2.0;
            let left = crossing(y[..i].iter().rev(), top, half).map(|d| d + offset + (end - i) as f64 / 2.0);
            let right = crossing(y[end + 1..].iter(), top, half).map(|d| d - offset + (end - i) as f64 / 2.0);
            let width = match (left, right) {
                (Some(l), Some(r)) => Some(l + r),
                // one side merges with a neighbour
                (Some(s), None) | (None, Some(s)) => Some(2.0 * s),
                (None, None) => None,
            };
            let valley = if left_end && right_end { 0.0 } else { valley / top };
            found.push(Top { index, height, width, valley });
        }
        i = end + 1;
    }
    found
}

/// Lowest value before something higher than `top` comes; true if nothing higher comes.
fn descend<'a>(values: impl Iterator<Item = &'a f64>, top: f64) -> (f64, bool) {
    let mut lowest = top;
    for v in values {
        if *v > top {
            return (lowest, false);
        }
        lowest = lowest.min(*v);
    }
    (lowest, true)
}

/// Distance at which a flank falls below `half`, if it does before rising again by more than a tenth.
fn crossing<'a>(values: impl Iterator<Item = &'a f64>, top: f64, half: f64) -> Option<f64> {
    let (mut before, mut lowest) = (top, top);
    for (k, v) in values.enumerate() {
        if *v <= half {
            let f = if before > *v { (before - half) / (before - v) } else { 0.0 };
            return Some(k as f64 + f);
        }
        if *v > lowest + 0.1 * top {
            return None;
        }
        lowest = lowest.min(*v);
        before = *v;
    }
    None
}

pub(crate) fn spectrum_axis(data: &Dataset) -> Result<&Axis> {
    let [axis] = data.axes.as_slice() else { return Err(Error::Dimensions(data.axes.len())) };
    if axis.domain != Domain::Frequency {
        return Err(Error::NotFrequency);
    }
    if data.block.re.len() != axis.size {
        return Err(Error::Inconsistent);
    }
    if axis.size == 0 {
        return Err(Error::Empty);
    }
    Ok(axis)
}

/// Finds the peaks of a 1D spectrum, sorted from high to low ppm.
pub fn pick(data: &Dataset, options: &PeakOptions) -> Result<Vec<Peak1d>> {
    let axis = spectrum_axis(data)?;
    let noise = options.noise.unwrap_or_else(|| noise::series(&data.block.re));
    if noise.sigma <= 0.0 {
        return Ok(Vec::new());
    }
    let (from, to) = match options.range {
        None => (0, axis.size),
        Some((a, b)) => index_range(axis, a, b)?,
    };
    // one more point on each side, so that a maximum at the border of the range is recognised
    let (start, end) = (from.saturating_sub(1), (to + 1).min(axis.size));
    let hertz = hertz_per_point(axis);
    let mut peaks = Vec::new();
    for sign in [1.0, -1.0] {
        if (sign > 0.0 && options.sign == Sign::Negative) || (sign < 0.0 && options.sign == Sign::Positive) {
            continue;
        }
        let y: Vec<f64> = data.block.re[start..end].iter().map(|v| sign * (finite(*v) - noise.offset)).collect();
        for top in maxima(&y, options.min_snr * noise.sigma, options.min_rise * noise.sigma) {
            let index = top.index + start as f64;
            if index < from as f64 - 0.5 || index > to as f64 - 0.5 {
                continue;
            }
            let height = sign * top.height + noise.offset;
            peaks.push((
                Peak1d {
                    position: axis.value(index),
                    index,
                    height,
                    snr: noise.ratio(height),
                    width_hz: top.width.map(|w| w * hertz),
                    hints: Vec::new(),
                },
                top.valley,
            ));
        }
    }
    peaks.sort_by(|a, b| b.0.snr.total_cmp(&a.0.snr));
    peaks.truncate(options.limit);
    let value = |i: f64| data.block.re.get(i.round() as usize).copied().map_or(noise.offset, finite);
    add_hints(&mut peaks, axis, noise, &value);
    let mut peaks: Vec<Peak1d> = peaks.into_iter().map(|p| p.0).collect();
    peaks.sort_by(|a, b| b.position.total_cmp(&a.position));
    Ok(peaks)
}

/// Typical width of the lines in points: the median over the highest ones.
fn typical_width(peaks: &[(Peak1d, f64)], hertz: f64) -> f64 {
    let mut widths: Vec<f64> = peaks.iter().take(40).filter_map(|p| p.0.width_hz).map(|w| w / hertz).collect();
    if widths.is_empty() { 2.0 } else { crate::stats::median(&mut widths) }
}

/// `peaks` come sorted by height, highest first.
fn add_hints(peaks: &mut [(Peak1d, f64)], axis: &Axis, noise: Noise, value: &dyn Fn(f64) -> f64) {
    let hertz = hertz_per_point(axis);
    let usual = typical_width(peaks, hertz);
    let proton = axis.nucleus.as_deref() == Some("1H");
    let above = |p: &Peak1d| p.height - noise.offset;
    for i in 0..peaks.len() {
        let (p, valley) = &peaks[i];
        let height = above(p);
        let mut hints = Vec::new();
        if p.index < 3.0 || p.index > axis.size as f64 - 4.0 {
            hints.push(Hint::Edge);
        }
        // the larger line whose foot reaches highest here
        let mut foot: Option<(f64, f64)> = None;
        let mut nearest: Option<(f64, f64)> = None;
        for (q, _) in peaks[..i].iter().filter(|(q, _)| above(q) * height > 0.0 && above(q).abs() >= 2.5 * height.abs())
        {
            let distance = (q.index - p.index).abs();
            let half = q.width_hz.map_or(usual, |w| (w / hertz).min(5.0 * usual)) / 2.0;
            let share = above(q) / (1.0 + (distance / half).powi(2)) / height;
            if share > 0.15 && foot.is_none_or(|f| share > f.1) {
                foot = Some((q.position, share));
            }
            if nearest.is_none_or(|n| distance < n.1) {
                nearest = Some((q.position, distance));
            }
        }
        match (nearest, foot) {
            (Some((of, distance)), _) if *valley > 0.5 && distance < 4.0 * usual => hints.push(Hint::Shoulder { of }),
            (_, Some((of, share))) => hints.push(Hint::Foot { of, share }),
            _ => {}
        }
        if proton && let Some(h) = satellite(&peaks[..i], peaks, p, hertz, noise, &value) {
            hints.push(h);
        }
        peaks[i].0.hints = hints;
    }
}

/// One-bond couplings of 13C to 1H, in Hz.
const ONE_BOND: (f64, f64) = (110.0, 250.0);

fn satellite(
    higher: &[(Peak1d, f64)],
    all: &[(Peak1d, f64)],
    p: &Peak1d,
    hertz: f64,
    noise: Noise,
    value: &dyn Fn(f64) -> f64,
) -> Option<Hint> {
    let height = p.height - noise.offset;
    let mut single = None;
    for (q, _) in higher {
        // 0.55 % of the main line each; the main line is often a little too low, satellites a little too broad
        let ratio = height / (q.height - noise.offset);
        let distance = (p.index - q.index) * hertz;
        let j = 2.0 * distance.abs();
        if !(0.002..0.012).contains(&ratio) || !(ONE_BOND.0..ONE_BOND.1).contains(&j) {
            continue;
        }
        let paired = all.iter().any(|(r, _)| {
            let other = (r.index - q.index) * hertz;
            let similar = (r.height - noise.offset) / height;
            (other + distance).abs() < 4.0 && (0.4..2.5).contains(&similar)
        });
        let hint = Hint::CarbonSatellite { of: q.position, j_hz: j, paired };
        if paired {
            return Some(hint);
        }
        // the partner may be buried under another signal; without one the usual range of couplings must do
        let hidden = (value(2.0 * q.index - p.index) - noise.offset) / height > 2.5;
        if hidden && (115.0..175.0).contains(&j) && (0.0035..0.008).contains(&ratio) {
            single = single.or(Some(hint));
        }
    }
    single
}

/// Joins peaks that are at most `gap_hz` apart to ranges for integrals and multiplets, each from high to low ppm and
/// widened by half the gap.
pub fn ranges(data: &Dataset, peaks: &[Peak1d], gap_hz: f64) -> Result<Vec<(f64, f64)>> {
    let axis = spectrum_axis(data)?;
    let hertz = hertz_per_point(axis);
    let mut indices: Vec<f64> = peaks.iter().map(|p| p.index).filter(|i| i.is_finite()).collect();
    indices.sort_by(f64::total_cmp);
    let mut found: Vec<(f64, f64)> = Vec::new();
    for i in indices {
        match found.last_mut() {
            Some(last) if (i - last.1) * hertz <= gap_hz => last.1 = i,
            _ => found.push((i, i)),
        }
    }
    let margin = gap_hz.max(0.0) / 2.0 / hertz;
    Ok(found.into_iter().map(|(a, b)| (axis.value(a - margin), axis.value(b + margin))).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::noise::tests::gauss;
    use spectro_io::{Block, Experiment};

    /// A spectrum of Lorentzian lines given as (ppm, height, width in Hz); 0.1 Hz per point at 300 MHz.
    pub(crate) fn lines(nucleus: &str, from: f64, size: usize, noise: f64, lines: &[(f64, f64, f64)]) -> Dataset {
        let mhz = 300.0;
        let step = -0.1 / mhz;
        let axis = Axis {
            size,
            domain: Domain::Frequency,
            unit: Unit::Ppm,
            first: from,
            step,
            nucleus: Some(nucleus.into()),
            reference_mhz: Some(mhz),
            width_hz: Some(size as f64 * 0.1),
            centre_ppm: None,
            group_delay: None,
            encoding: None,
            sampling: None,
        };
        let mut re = gauss(size, noise, 5);
        for (i, v) in re.iter_mut().enumerate() {
            let x = axis.value(i as f64);
            *v += lines.iter().map(|(p, h, w)| h / (1.0 + ((x - p) * mhz * 2.0 / w).powi(2))).sum::<f64>();
        }
        Dataset {
            axes: vec![axis],
            block: Block { re, im: None },
            experiment: Experiment::unknown(),
            remarks: vec![],
            x: None,
        }
    }

    #[test]
    fn position_height_and_width() {
        let data = lines("13C", 10.0, 20000, 1.0, &[(8.12345, 1000.0, 1.7), (6.5, -400.0, 3.0)]);
        let found = pick(&data, &PeakOptions::default()).unwrap();
        assert_eq!(found.len(), 2);
        assert!((found[0].position - 8.12345).abs() < 1e-4);
        assert!((found[0].height - 1000.0).abs() < 10.0);
        assert!((found[0].width_hz.unwrap() - 1.7).abs() < 0.1);
        assert!(found[1].height < -390.0 && (found[1].width_hz.unwrap() - 3.0).abs() < 0.2);
        assert!(found.iter().all(|p| p.hints.is_empty()));
        let positive = PeakOptions { sign: Sign::Positive, ..PeakOptions::default() };
        assert_eq!(pick(&data, &positive).unwrap().len(), 1);
        let upper = PeakOptions { range: Some((9.0, 8.0)), ..PeakOptions::default() };
        assert_eq!(pick(&data, &upper).unwrap().len(), 1);
    }

    #[test]
    fn foot_and_shoulder_are_named_but_kept() {
        // large line 2 Hz wide; small ones 12 Hz (on the foot), 2.5 Hz (shoulder) and 300 Hz away
        let hz = |d: f64| 5.0 + d / 300.0;
        let data = lines(
            "13C",
            7.0,
            20000,
            1.0,
            &[(hz(0.0), 10000.0, 2.0), (hz(12.0), 150.0, 1.5), (hz(-3.2), 2500.0, 1.5), (hz(300.0), 150.0, 2.0)],
        );
        let found = pick(&data, &PeakOptions::default()).unwrap();
        let at = |d: f64| found.iter().find(|p| (p.position - hz(d)).abs() < 0.3 / 300.0).unwrap();
        assert!(matches!(at(12.0).hints[..], [Hint::Foot { .. }]), "{:?}", at(12.0));
        assert!(matches!(at(-3.2).hints[..], [Hint::Shoulder { .. }]), "{:?}", at(-3.2));
        assert!(at(0.0).hints.is_empty() && at(300.0).hints.is_empty());
    }

    #[test]
    fn satellites_of_a_methyl_line() {
        let data = lines(
            "1H",
            6.0,
            30000,
            1.0,
            &[
                (5.0, 20000.0, 1.0),
                (5.0 + 63.5 / 300.0, 110.0, 1.0),
                (5.0 - 63.5 / 300.0, 105.0, 1.0),
                (4.0, 110.0, 1.0),
            ],
        );
        let found = pick(&data, &PeakOptions::default()).unwrap();
        let satellites: Vec<f64> = found
            .iter()
            .filter_map(|p| match p.hints[..] {
                [Hint::CarbonSatellite { j_hz, paired: true, .. }] => Some(j_hz),
                _ => None,
            })
            .collect();
        assert_eq!(satellites.len(), 2);
        assert!(satellites.iter().all(|j| (j - 127.0).abs() < 0.5));
        assert!(found.iter().any(|p| (p.position - 4.0).abs() < 0.001 && p.hints.is_empty()));
    }
}
