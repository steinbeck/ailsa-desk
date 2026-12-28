//! Peaks of spectra that are not NMR: mass, infrared, UV/Vis. Nothing is concluded from them here.

use crate::place;
use spectro_dsp::noise::Noise;
use spectro_dsp::peaks::{PeakOptions, Sign};
use spectro_io::{Dataset, Unit};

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
        return spectro_dsp::noise::overall(data).unwrap_or_default();
    }
    let mut heights: Vec<f64> = data.block.re.iter().copied().filter(|v| v.is_finite() && *v > 0.0).collect();
    if heights.is_empty() {
        return Noise::default();
    }
    let middle = heights.len() / 2;
    heights.select_nth_unstable_by(middle, f64::total_cmp);
    Noise { sigma: heights.get(middle).copied().unwrap_or(0.0), offset: 0.0 }
}

/// In a transmission spectrum the bands point down from the level of the light that passes.
pub fn points_down(data: &Dataset) -> bool {
    let mut values: Vec<f64> = data.block.re.iter().copied().filter(|v| v.is_finite()).collect();
    if values.is_empty() || data.axes.first().is_some_and(|a| a.unit == Unit::MassToCharge) {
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
            sign: if points_down(data) { Sign::Negative } else { Sign::Positive },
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
    let sign = if points_down(data) { -1.0 } else { 1.0 };
    let value = |i: &usize| data.block.re.get(*i).copied().unwrap_or(0.0) * sign;
    (from..=to).max_by(|a, b| value(a).total_cmp(&value(b))).map_or(at, |i| place::value(data, 0, i as f64))
}
