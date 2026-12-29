//! Peaks of spectra that are not NMR: mass, infrared, UV/Vis. Nothing is concluded from them here.

use crate::place;
use spectro_dsp::noise::Noise;
use spectro_dsp::peaks::{PeakOptions, Sign};
use spectro_io::{Dataset, ExperimentKind, Quantity, Unit};

/// A peak with its position in the unit of the axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub at: f64,
    pub height: f64,
    pub snr: f64,
}

pub fn is_nmr(data: &Dataset) -> bool {
    data.axes.iter().all(|a| matches!(a.unit, Unit::Ppm | Unit::Hertz))
}

/// True if each point is a peak of its own (centroids), false if the points follow the shape of a curve.
pub fn is_sticks(data: &Dataset) -> bool {
    let (Some(x), Some(axis)) = (&data.x, data.axes.first()) else { return false };
    if axis.unit != Unit::MassToCharge || x.len() < 2 {
        return axis.unit == Unit::MassToCharge;
    }
    // Along the shape of a peak points follow each other within some ppm; peaks of their own lie farther apart.
    let mut gaps: Vec<f64> = x.windows(2).map(|w| (w[1] - w[0]).abs() / w[0].abs().max(1.0)).collect();
    let middle = gaps.len() / 2;
    gaps.select_nth_unstable_by(middle, f64::total_cmp);
    gaps.get(middle).is_some_and(|g| *g > 1e-4)
}

/// What a peak is measured against. A mass spectrum of peaks has no noise between them; the usual height of its small
/// peaks takes that place.
pub fn noise(data: &Dataset) -> Noise {
    if !is_sticks(data) {
        let noise = spectro_dsp::noise::overall(data).unwrap_or_default();
        // A broad band can take up most of such a curve; its middle is no baseline. Heights count from where least is absorbed.
        let curve = !is_nmr(data) && data.dimensions() == 1;
        let values = data.block.re.iter().copied().filter(|v| v.is_finite());
        let foot = if direction(data).down { values.reduce(f64::max) } else { values.reduce(f64::min) };
        let sigma = if curve && is_ultraviolet(data) { unsteadiness(data) } else { noise.sigma };
        return Noise { offset: foot.filter(|_| curve).unwrap_or(noise.offset), sigma };
    }
    let mut heights: Vec<f64> = data.block.re.iter().copied().filter(|v| v.is_finite() && *v > 0.0).collect();
    if heights.is_empty() {
        return Noise::default();
    }
    let middle = heights.len() / 2;
    heights.select_nth_unstable_by(middle, f64::total_cmp);
    Noise { sigma: heights.get(middle).copied().unwrap_or(0.0), offset: 0.0 }
}

fn is_ultraviolet(data: &Dataset) -> bool {
    let nanometres = || data.axes.first().is_some_and(|a| a.unit == Unit::Nanometre);
    match data.experiment.kind {
        ExperimentKind::UvVis => true,
        ExperimentKind::Unknown => nanometres(),
        _ => false,
    }
}

/// Noise of a curve without a quiet place: bands in the ultraviolet are so broad that every stretch of the spectrum is part of
/// one, and its spread would be the shape of the band. What remains is how far each point lies off the line through its
/// neighbours.
fn unsteadiness(data: &Dataset) -> f64 {
    let y = &data.block.re;
    let mut off: Vec<f64> = (1..y.len().saturating_sub(1))
        .filter_map(|i| {
            let at = |k: usize| Some((place::value(data, 0, k as f64), *y.get(k)?));
            let ((a, before), (x, here), (b, after)) = (at(i - 1)?, at(i)?, at(i + 1)?);
            let share = if a == b { 0.5 } else { (x - a) / (b - a) };
            let apart = here - (before + share * (after - before));
            // Three values scatter, each with its weight.
            Some(apart.abs() / (1.0 + share.powi(2) + (1.0 - share).powi(2)).sqrt()).filter(|v| v.is_finite())
        })
        .collect();
    let finite = || y.iter().copied().filter(|v| v.is_finite());
    let height = finite().reduce(f64::max).unwrap_or(0.0) - finite().reduce(f64::min).unwrap_or(0.0);
    // A drawn curve may have no noise at all; a ten-thousandth of its height is less than anybody can see.
    let least = height * 1e-4;
    if off.is_empty() {
        return least;
    }
    let middle = off.len() / 2;
    off.select_nth_unstable_by(middle, f64::total_cmp);
    // From the median of the distances to a standard deviation.
    (off.get(middle).copied().unwrap_or(0.0) * 1.4826).max(least)
}

/// Which way the bands of a spectrum point that is not NMR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Direction {
    pub down: bool,
    /// The file does not say it, and the app decided.
    pub assumed: bool,
}

/// The one place that decides it; search, click, drawing and labels all ask here. What the file says about its vertical axis
/// comes first. Without that, bands in the ultraviolet point up, as nearly everybody draws them, and infrared spectra, which
/// are drawn either way, are judged by their values.
pub fn direction(data: &Dataset) -> Direction {
    if let Some(quantity) = data.vertical.as_ref().and_then(|v| v.quantity) {
        return Direction { down: quantity == Quantity::Transmission, assumed: false };
    }
    let unit = data.axes.first().map(|a| a.unit);
    match (data.experiment.kind, unit) {
        // Scattered light and counted ions leave no choice.
        (ExperimentKind::Raman, _) | (_, Some(Unit::MassToCharge)) => Direction { down: false, assumed: false },
        (ExperimentKind::UvVis, _) | (ExperimentKind::Unknown, Some(Unit::Nanometre)) => {
            Direction { down: false, assumed: true }
        }
        (_, unit) => {
            let optical = matches!(unit, Some(Unit::PerCentimetre | Unit::Nanometre));
            Direction { down: hangs_from_the_top(data), assumed: optical }
        }
    }
}

/// Most values lie near the highest one, as where light passes nearly everywhere.
fn hangs_from_the_top(data: &Dataset) -> bool {
    let mut values: Vec<f64> = data.block.re.iter().copied().filter(|v| v.is_finite()).collect();
    if values.is_empty() {
        return false;
    }
    values.sort_by(f64::total_cmp);
    let at = |share: f64| values.get((share * (values.len() - 1) as f64) as usize).copied().unwrap_or(0.0);
    at(0.5) - at(0.0) > at(1.0) - at(0.5)
}

/// Peaks that stand out by at least so many times the noise, in the whole spectrum or between two positions.
pub fn find(
    data: &Dataset,
    noise: Noise,
    min_snr: f64,
    range: Option<(f64, f64)>,
    most: usize,
) -> spectro_dsp::Result<Vec<Mark>> {
    let inside = |at: f64| range.is_none_or(|(a, b)| at >= a.min(b) && at <= a.max(b));
    let mut marks: Vec<Mark> = if is_sticks(data) {
        let all = data.block.re.iter().enumerate();
        all.filter(|(_, v)| v.is_finite() && **v > 0.0 && noise.ratio(**v) >= min_snr)
            .map(|(i, v)| Mark { at: place::value(data, 0, i as f64), height: *v, snr: noise.ratio(*v) })
            .collect()
    } else {
        let options = PeakOptions {
            min_snr,
            // A band has to rise above the valleys beside it, not only above the lowest place of a sloping baseline.
            min_rise: min_snr,
            sign: if direction(data).down { Sign::Negative } else { Sign::Positive },
            noise: Some(noise),
            ..PeakOptions::default()
        };
        let found = spectro_dsp::peaks::pick(data, &options)?;
        found.iter().map(|p| Mark { at: place::value(data, 0, p.index), height: p.height, snr: p.snr }).collect()
    };
    marks.retain(|m| inside(m.at));
    marks.sort_by(|a, b| b.snr.total_cmp(&a.snr));
    marks.truncate(most);
    marks.sort_by(|a, b| b.at.total_cmp(&a.at));
    Ok(marks)
}

/// The peak a position is meant for: the one that stands out most within half a percent of the spectrum.
pub fn nearest(data: &Dataset, at: f64) -> f64 {
    let last = data.block.re.len().saturating_sub(1) as f64;
    let reach = (place::value(data, 0, last) - place::value(data, 0, 0.0)).abs() * 0.005;
    let ends = [place::index(data, 0, at - reach), place::index(data, 0, at + reach)];
    let from = ends[0].min(ends[1]).ceil().clamp(0.0, last) as usize;
    let to = ends[0].max(ends[1]).floor().clamp(0.0, last) as usize;
    let sign = if direction(data).down { -1.0 } else { 1.0 };
    let value = |i: &usize| data.block.re.get(*i).copied().unwrap_or(0.0) * sign;
    (from..=to).max_by(|a, b| value(a).total_cmp(&value(b))).map_or(at, |i| place::value(data, 0, i as f64))
}
