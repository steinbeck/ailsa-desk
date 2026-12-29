//! Finding the phase without help.
//!
//! # Method and why
//!
//! A line in pure absorption is narrow; any admixture of dispersion adds tails that fall off slowly and reach far. The sum of
//! the absolute values of the real part in the surroundings of a line is therefore smallest at the right phase. In
//! contrast to criteria that ask for positive spectra or for minimal entropy with a penalty for negative values, this one does
//! not care about the sign of a line, so DEPT, APT and edited HSQC need no special treatment.
//!
//! Each line gives this sum as a function of the angle (0° to 180°, as the sign is left open). Every line counts by its own
//! relative curve, not by its height, so a solvent line of odd shape is one voice among many. `phase0` and `phase1` are then the
//! straight line over the axis that is best on average for all lines; a mild preference for small `phase1` decides where the
//! data do not. Last comes the sign, the only step that needs an assumption; the result says which one was used.

use crate::error::{Error, Result};
use crate::noise;
use crate::process::{Parts, Unphased, turn_both};
use crate::recipe::Recipe;
use crate::stats::median;
use crate::transform::C64;
use rayon::prelude::*;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use spectro_io::{Axis, ExperimentKind, Unit};

/// Phase of one dimension, for a pivot of 0 (high-ppm edge).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Phase {
    pub phase0: f64,
    pub phase1: f64,
    /// Number of lines the result rests on.
    pub lines: usize,
    /// How much worse the sum of absolute values is a quarter turn away, 0 (no information) to about 1.
    pub contrast: f64,
    /// The sum itself for this phase, relative to that of the magnitudes: about 0.35 for clean absorption.
    pub misfit: f64,
}

/// What the sign of the spectrum was decided by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignBasis {
    /// Most of the area is positive.
    Majority,
    /// Lines at low field (sp2 CH) were made positive; used for DEPT-135 and edited spectra, where CH2 is negative.
    LowField,
    /// Most of the area is positive, but in this kind of spectrum both signs are expected and nothing told which is
    /// which. A person should look.
    Unsure,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoPhase {
    /// Slowest dimension first. Dimensions shown as magnitude have phase 0.
    pub dims: Vec<Phase>,
    pub sign: SignBasis,
}

impl AutoPhase {
    /// Whether the lines gave too little to go by: turning the spectrum a quarter turn further would hardly look worse. A person should
    /// look before such a phase is used. In 171 measurements the contrast was above 0.33 or below 0.25, and each of the latter for
    /// which another phase is known was wrong by 36 degrees or more.
    pub fn is_doubtful(&self) -> bool {
        self.dims.iter().any(|p| p.lines > 0 && p.contrast < CLEAR)
    }

    /// Writes the phases into a recipe.
    pub fn apply(&self, recipe: &mut Recipe) {
        for (d, p) in recipe.dims.iter_mut().zip(&self.dims) {
            d.phase0 = p.phase0;
            d.phase1 = p.phase1;
            d.pivot = 0.0;
        }
    }
}

/// Contrast from which the lines clearly ask for one phase.
pub const CLEAR: f64 = 0.3;
const ANGLES: usize = 180;
const LINES: usize = 160;

/// The surroundings of one line along one dimension.
struct Region {
    /// Position on the axis, 0 to 1.
    x: f64,
    weight: f64,
    /// Relative sum of absolute real parts for each angle.
    curve: Vec<f64>,
    /// Values around the line, not turned.
    values: Vec<C64>,
}

impl Region {
    /// `values` reach equally far to both sides of the line.
    fn new(x: f64, weight: f64, mut values: Vec<C64>) -> Self {
        // An uneven baseline would pull the result: dispersion on one side makes a raised baseline smaller. The mean of both
        // ends is free of the tails of dispersion, which are opposite there, and serves as the local zero.
        let edge = (values.len() / 6).max(1);
        let middle = |v: &[C64]| {
            let mut re: Vec<f64> = v.iter().map(|z| z.re).collect();
            let mut im: Vec<f64> = v.iter().map(|z| z.im).collect();
            C64::new(median(&mut re), median(&mut im))
        };
        let zero = (middle(&values[..edge]) + middle(&values[values.len() - edge..])) * 0.5;
        values.iter_mut().for_each(|z| *z -= zero);
        let total: f64 = values.iter().map(|z| z.norm()).sum::<f64>().max(1e-300);
        let curve = (0..ANGLES)
            .map(|a| {
                let (s, c) = (a as f64).to_radians().sin_cos();
                // real part after turning by -a
                values.iter().map(|z| (z.re * c + z.im * s).abs()).sum::<f64>() / total
            })
            .collect();
        Self { x, weight, curve, values }
    }

    /// Whether this looks like a line. Over a wide enough range neither the absorption nor the dispersion of a line comes
    /// close to the sum of the magnitudes; where it does, the range shows only the top of something broad.
    fn is_line(&self) -> bool {
        let (low, high) = self.curve.iter().fold((f64::MAX, 0.0f64), |(l, h), c| (l.min(*c), h.max(*c)));
        low > 0.22 && high - low > 0.1
    }

    fn cost(&self, angle: f64) -> f64 {
        let a = angle.rem_euclid(ANGLES as f64);
        let k = a as usize % ANGLES;
        let f = a - a.floor();
        self.curve[k] * (1.0 - f) + self.curve[(k + 1) % ANGLES] * f
    }

    /// Area of the real part after turning by minus `angle` degrees.
    fn area(&self, angle: f64) -> f64 {
        let (s, c) = angle.to_radians().sin_cos();
        self.values.iter().map(|z| z.re * c + z.im * s).sum()
    }
}

/// Leaves out what is no line, unless nothing would remain.
fn lines_only(regions: Vec<Region>) -> Vec<Region> {
    if regions.iter().any(Region::is_line) { regions.into_iter().filter(Region::is_line).collect() } else { regions }
}

fn average(regions: &[Region], phase0: f64, phase1: f64) -> f64 {
    let (sum, weight) =
        regions.iter().fold((0.0, 0.0), |(s, w), r| (s + r.weight * r.cost(phase0 + phase1 * r.x), w + r.weight));
    sum / weight.max(1e-300)
}

/// What is known about a dimension before looking at the lines.
struct Expected {
    /// Likely pairs of `phase0` and `phase1`, each with what it costs to choose it.
    pairs: &'static [(f64, f64, f64)],
    /// How far `phase1` may be from them.
    reach: f64,
    /// Deviation of the phase in the middle of the lines, and of `phase1`, that costs one hundredth. The difference
    /// between right and a quarter turn off is about 0.4.
    cost: (f64, f64),
}

/// Direct dimension: anything is possible, small `phase1` more likely.
const ANY: Expected = Expected { pairs: &[(0.0, 0.0, 0.0)], reach: 540.0, cost: (f64::INFINITY, 360.0) };

/// Direct dimension of 2D data: as above, but fewer lines, so no wild values.
const MODERATE: Expected = Expected { pairs: &[(0.0, 0.0, 0.0)], reach: 180.0, cost: (f64::INFINITY, 120.0) };

/// Indirect dimension: the pulse sequence fixes the phase, as the first point is taken at time zero or half a step late. Some
/// sequences with echo and antiecho add a quarter turn (seen in a sensitivity-enhanced HSQC of a Varian spectrometer).
const INDIRECT: Expected = Expected {
    pairs: &[
        (0.0, 0.0, 0.0),
        (90.0, -180.0, 0.0),
        (-90.0, 180.0, 0.0),
        (90.0, 0.0, 0.03),
        (0.0, -180.0, 0.03),
        (0.0, 180.0, 0.03),
        (0.0, 360.0, 0.03),
        (0.0, -360.0, 0.03),
    ],
    reach: 60.0,
    cost: (15.0, 60.0),
};

/// Best straight line for all regions.
fn fit(regions: &[Region], expected: &Expected) -> Phase {
    let weight: f64 = regions.iter().map(|r| r.weight).sum::<f64>().max(1e-300);
    let middle = regions.iter().map(|r| r.weight * r.x).sum::<f64>() / weight;
    let Expected { pairs, reach, cost: (cost0, cost1) } = *expected;
    let objective = |at_middle: f64, p1: f64| {
        let penalty = pairs.iter().map(|(e0, e1, extra)| {
            // the sign is open, so a half turn is no deviation
            let away = (at_middle - e0 - e1 * middle + 90.0).rem_euclid(180.0) - 90.0;
            extra + 0.01 * ((away / cost0).powi(2) + ((p1 - e1) / cost1).powi(2) + 0.1 * (p1 - e1).abs() / cost1)
        });
        average(regions, at_middle - p1 * middle, p1) + penalty.fold(f64::INFINITY, f64::min)
    };
    // coarse grid, then the best places in detail; the middle of the lines is what the data determine best
    let slopes: Vec<f64> = pairs
        .iter()
        .flat_map(|(_, e1, _)| {
            let steps = (reach / 12.0).ceil().max(1.0) as i32;
            (-steps..=steps).map(move |i| e1 + f64::from(i) * reach / f64::from(steps))
        })
        .collect();
    let mut grid: Vec<(f64, f64, f64)> = slopes
        .par_iter()
        .flat_map_iter(|p1| (0..36).map(move |k| (5.0 * f64::from(k), *p1)))
        .map(|(m, p1)| (objective(m, p1), m, p1))
        .collect();
    grid.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut starts: Vec<(f64, f64, f64)> = Vec::new();
    for g in grid {
        let near = |s: &(f64, f64, f64)| (s.1 - g.1).abs() < 15.0 && (s.2 - g.2).abs() < 40.0;
        if starts.len() < 5 && !starts.iter().any(near) {
            starts.push(g);
        }
    }
    let refined = starts.into_par_iter().map(|(mut cost, mut at_middle, mut slope)| {
        let mut step = (2.5, 10.0);
        while step.0 > 0.02 {
            let mut improved = false;
            for (d0, d1) in
                [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)]
            {
                let (m, s) = (at_middle + d0 * step.0, slope + d1 * step.1);
                let c = objective(m, s);
                if c < cost {
                    (cost, at_middle, slope, improved) = (c, m, s, true);
                }
            }
            if !improved {
                step = (step.0 / 2.0, step.1 / 2.0);
            }
        }
        (cost, at_middle, slope)
    });
    let best = refined.min_by(|a, b| a.0.total_cmp(&b.0));
    let (_, at_middle, slope) = best.unwrap_or((0.0, 0.0, 0.0));
    let phase0 = at_middle - slope * middle;
    let (here, there) = (average(regions, phase0, slope), average(regions, phase0 + 90.0, slope));
    let contrast = ((there - here) / there.max(1e-300)).max(0.0);
    Phase { phase0, phase1: slope, lines: regions.len(), contrast, misfit: here }
}

/// Indices of the highest local maxima of a magnitude trace with their widths at half height, highest first.
fn lines_of(magnitude: &[f64], limit: f64, count: usize) -> Vec<(usize, usize)> {
    let n = magnitude.len();
    let mut tops: Vec<usize> = (1..n.saturating_sub(1))
        .filter(|&i| magnitude[i] > limit && magnitude[i] >= magnitude[i - 1] && magnitude[i] > magnitude[i + 1])
        .collect();
    tops.sort_by(|&a, &b| magnitude[b].total_cmp(&magnitude[a]));
    let mut found: Vec<(usize, usize)> = Vec::new();
    for i in tops {
        if found.len() >= count {
            break;
        }
        // wiggles and shoulders of a line already taken add nothing
        if found.iter().any(|&(k, w)| i.abs_diff(k) <= 2 * w) {
            continue;
        }
        let half = magnitude[i] / 2.0;
        let left = (0..i).rev().take_while(|&k| magnitude[k] > half).count();
        let right = (i + 1..n).take_while(|&k| magnitude[k] > half).count();
        found.push((i, (left + right + 1).max(2)));
    }
    found
}

fn weight(height: f64, sigma: f64) -> f64 {
    // beyond a ratio of 50 a line does not become more trustworthy
    (height / sigma.max(1e-300) / 50.0).min(1.0)
}

fn cut(trace: &[C64], centre: usize, width: usize) -> Vec<C64> {
    around(trace, centre, (12 * width).clamp(12, trace.len() / 8 + 12))
}

/// Values up to `reach` points on both sides, fewer near an end of the trace.
fn around(trace: &[C64], centre: usize, reach: usize) -> Vec<C64> {
    let reach = reach.min(centre).min(trace.len() - 1 - centre);
    trace[centre - reach..=centre + reach].to_vec()
}

/// Low-field limit above which lines belong to CH, or none if the spectrum does not allow the conclusion.
fn low_field(kind: ExperimentKind, edited: Option<bool>, axis: &Axis) -> Option<f64> {
    let carbon = axis.nucleus.as_deref() == Some("13C");
    (carbon && (kind == ExperimentKind::Dept135 || (kind == ExperimentKind::Hsqc && edited != Some(false))))
        .then_some(120.0)
}

/// Phases that turn all lines into pure absorption.
pub fn find(spectrum: &Unphased, recipe: &Recipe) -> Result<AutoPhase> {
    if recipe.dims.len() != spectrum.axes().len() {
        return Err(Error::Setting("settings do not match the number of dimensions".into()));
    }
    match &spectrum.parts {
        Parts::One(line) => {
            if recipe.dims[0].magnitude {
                return Ok(AutoPhase { dims: vec![still()], sign: SignBasis::Majority });
            }
            one(line, spectrum)
        }
        Parts::Two { points, .. } if spectrum.axes()[0].unit == Unit::Rows && !recipe.dims[1].magnitude => {
            // Every row was recorded in the same way; the strongest one tells the phase of all.
            let rows = spectrum.axes()[0].size;
            let value = |p: &[Complex<f32>; 2]| C64::new(f64::from(p[0].re), f64::from(p[0].im));
            let line = |row: usize| points.iter().skip(row).step_by(rows).map(value).collect::<Vec<C64>>();
            let strength = |row: usize| points.iter().skip(row).step_by(rows).map(|p| value(p).norm_sqr()).sum::<f64>();
            let strongest = (0..rows).max_by(|a, b| strength(*a).total_cmp(&strength(*b))).unwrap_or(0);
            let mut found = one(&line(strongest), spectrum)?;
            found.dims.insert(0, still());
            Ok(found)
        }
        Parts::Two { single, .. } => {
            if *single {
                return Ok(AutoPhase { dims: vec![still(); 2], sign: SignBasis::Majority });
            }
            two(spectrum, recipe)
        }
    }
}

fn still() -> Phase {
    Phase { phase0: 0.0, phase1: 0.0, lines: 0, contrast: 0.0, misfit: 0.0 }
}

/// How well phases from elsewhere suit the lines, one number per dimension as in [`Phase::misfit`], so that both can be compared.
/// `phases` are `phase0` and `phase1` for a pivot of 0, slowest dimension first.
pub fn misfit(spectrum: &Unphased, recipe: &Recipe, phases: &[[f64; 2]]) -> Result<Vec<f64>> {
    if recipe.dims.len() != spectrum.axes().len() || phases.len() != recipe.dims.len() {
        return Err(Error::Setting("settings do not match the number of dimensions".into()));
    }
    let regions = match &spectrum.parts {
        Parts::One(line) => vec![regions_of_one(line)?],
        Parts::Two { .. } => regions_of_two(spectrum, recipe)?.1.into(),
    };
    let all = regions.iter().zip(phases).zip(&recipe.dims);
    Ok(all.map(|((r, p), d)| if d.magnitude { 0.0 } else { average(r, p[0], p[1]) }).collect())
}

fn regions_of_one(line: &[C64]) -> Result<Vec<Region>> {
    let n = line.len();
    let magnitude: Vec<f64> = line.iter().map(|z| z.norm()).collect();
    let noise = noise::series(&magnitude);
    let highest = magnitude.iter().copied().fold(0.0, f64::max);
    // noise alone reaches 5 standard deviations above its middle in a spectrum of this size
    let found = [12.0, 7.0]
        .iter()
        .map(|times| lines_of(&magnitude, noise.level(*times).max(highest * 1e-4), LINES))
        .find(|lines| !lines.is_empty())
        .unwrap_or_default();
    if found.is_empty() {
        return Err(Error::NoSignal);
    }
    let regions: Vec<Region> = found
        .iter()
        .map(|&(i, w)| Region::new(i as f64 / n as f64, weight(magnitude[i], noise.sigma), cut(line, i, w)))
        .collect();
    Ok(lines_only(regions))
}

fn one(line: &[C64], spectrum: &Unphased) -> Result<AutoPhase> {
    let n = line.len();
    let regions = regions_of_one(line)?;
    let mut phase = fit(&regions, &ANY);
    let axis = &spectrum.axes()[spectrum.axes().len() - 1];
    let kind = spectrum.experiment().kind;
    let areas = regions.iter().map(|r| (axis.value(r.x * n as f64), r.area(phase.phase0 + phase.phase1 * r.x)));
    let (flip, sign) =
        decide_sign(areas, low_field(kind, None, axis), matches!(kind, ExperimentKind::Dept135 | ExperimentKind::Apt));
    if flip {
        phase.phase0 += 180.0;
    }
    phase.phase0 = wrap(phase.phase0);
    Ok(AutoPhase { dims: vec![phase], sign })
}

fn wrap(angle: f64) -> f64 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// Whether to turn everything over, and on what grounds. `areas` holds position and area of each line.
fn decide_sign(areas: impl Iterator<Item = (f64, f64)>, above: Option<f64>, mixed: bool) -> (bool, SignBasis) {
    let (mut all, mut size, mut low, mut low_size) = (0.0, 0.0, 0.0, 0.0);
    for (position, area) in areas {
        all += area;
        size += area.abs();
        if above.is_some_and(|a| position > a) {
            low += area;
            low_size += area.abs();
        }
    }
    if low_size > 0.0 && low.abs() > 0.6 * low_size {
        (low < 0.0, SignBasis::LowField)
    } else if mixed || all.abs() < 0.3 * size {
        (all < 0.0, SignBasis::Unsure)
    } else {
        (all < 0.0, SignBasis::Majority)
    }
}

/// Row and column of each line of a matrix.
type Places = Vec<(usize, usize)>;

/// Lines of a matrix and what surrounds them along each dimension, slowest first; empty for one shown as magnitude.
fn regions_of_two(spectrum: &Unphased, recipe: &Recipe) -> Result<(Places, [Vec<Region>; 2])> {
    let Parts::Two { points, .. } = &spectrum.parts else { return Err(Error::Dimensions(1)) };
    let (n1, n2) = (spectrum.axes()[0].size, spectrum.axes()[1].size);
    let at = |i: usize, j: usize| {
        let [r, q] = points[j * n1 + i];
        let big = |z: rustfft::num_complex::Complex<f32>| C64::new(f64::from(z.re), f64::from(z.im));
        (big(r), big(q))
    };
    let size = |i: usize, j: usize| {
        let (r, q) = at(i, j);
        (r.norm_sqr() + q.norm_sqr()).sqrt()
    };
    // strongest point of every column, then the best columns apart from each other
    let tops: Vec<(usize, f64)> = (0..n2)
        .into_par_iter()
        .map(|j| (0..n1).map(|i| (i, size(i, j))).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a }))
        .collect();
    let sample: Vec<f64> = (0..n2)
        .step_by((n2 / 256).max(1))
        .flat_map(|j| (0..n1).step_by((n1 / 128).max(1)).map(move |i| (i, j)))
        .map(|(i, j)| size(i, j))
        .collect();
    let noise = noise::series(&sample);
    let ridge: Vec<f64> = tops.iter().map(|t| t.1).collect();
    let highest = ridge.iter().copied().fold(0.0, f64::max);
    let limit = noise.level(12.0).max(highest * 0.01);
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (j, _) in lines_of(&ridge, limit, LINES) {
        found.push((tops[j].0, j));
    }
    if found.is_empty() {
        return Err(Error::NoSignal);
    }
    // further lines in the same columns, for the indirect dimension
    let strongest: Vec<usize> = found.iter().take(40).map(|f| f.1).collect();
    for j in strongest {
        let column: Vec<f64> = (0..n1).map(|i| size(i, j)).collect();
        // a strong line leaves a streak of t1 noise in its column
        let least = noise::series(&column).level(12.0).max(ridge[j] * 0.1).max(limit);
        for (i, _) in lines_of(&column, least, 8) {
            if !found.iter().any(|&(a, b)| a.abs_diff(i) < 4 && b.abs_diff(j) < 4) {
                found.push((i, j));
            }
        }
    }

    let along_direct = |i: usize, j: usize| -> Region {
        // of the two parts of the indirect dimension take the mixture that holds the line, whatever its phase
        let trace: Vec<(C64, C64)> = (0..n2).map(|k| at(i, k)).collect();
        let near = &trace[j.saturating_sub(3)..(j + 4).min(n2)];
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for (r, q) in near {
            a += r.re * r.re + q.re * q.re;
            b += r.im * r.im + q.im * q.im;
            c += r.re * r.im + q.re * q.im;
        }
        let angle = 0.5 * (2.0 * c).atan2(a - b);
        let (s, k) = angle.sin_cos();
        let mixed: Vec<C64> = trace.iter().map(|(r, q)| C64::new(r.re * k + r.im * s, q.re * k + q.im * s)).collect();
        // `r` and `q` are real and imaginary part of the transform in the direct dimension
        region(&mixed, j, noise.sigma)
    };
    let along_indirect = |i: usize, j: usize| -> Region {
        let trace: Vec<(C64, C64)> = (0..n1).map(|k| at(k, j)).collect();
        let near = &trace[i.saturating_sub(3)..(i + 4).min(n1)];
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for (r, q) in near {
            a += r.norm_sqr();
            b += q.norm_sqr();
            c += r.re * q.re + r.im * q.im;
        }
        let angle = 0.5 * (2.0 * c).atan2(a - b);
        let (s, k) = angle.sin_cos();
        let mixed: Vec<C64> = trace.iter().map(|(r, q)| r * k + q * s).collect();
        region(&mixed, i, noise.sigma)
    };

    let along = |d: usize| -> Vec<Region> {
        if recipe.dims[d].magnitude {
            return Vec::new();
        }
        let lines = found.par_iter().take(120);
        let regions = lines.map(|&(i, j)| if d == 1 { along_direct(i, j) } else { along_indirect(i, j) }).collect();
        lines_only(regions)
    };
    let regions = [along(0), along(1)];
    Ok((found, regions))
}

fn two(spectrum: &Unphased, recipe: &Recipe) -> Result<AutoPhase> {
    let Parts::Two { points, .. } = &spectrum.parts else { return Err(Error::Dimensions(1)) };
    let (n1, n2) = (spectrum.axes()[0].size, spectrum.axes()[1].size);
    let at = |i: usize, j: usize| {
        let [r, q] = points[j * n1 + i];
        let big = |z: rustfft::num_complex::Complex<f32>| C64::new(f64::from(z.re), f64::from(z.im));
        (big(r), big(q))
    };
    let (found, [indirect, direct]) = regions_of_two(spectrum, recipe)?;
    let (indirect_turns, direct_turns) = (!recipe.dims[0].magnitude, !recipe.dims[1].magnitude);
    let mut p2 = if direct_turns { fit(&direct, &MODERATE) } else { still() };
    let p1 = if indirect_turns { fit(&indirect, &INDIRECT) } else { still() };

    let kind = spectrum.experiment().kind;
    let edited = spectrum.experiment().edited;
    let axis = &spectrum.axes()[0];
    let areas = found.iter().map(|&(i, j)| {
        let turn = |p: &Phase, k: usize, n: usize| {
            C64::from_polar(1.0, -(p.phase0 + p.phase1 * k as f64 / n as f64).to_radians())
        };
        let mut sum = 0.0;
        for a in i.saturating_sub(2)..(i + 3).min(n1) {
            for b in j.saturating_sub(3)..(j + 4).min(n2) {
                let (r, q) = at(a, b);
                sum += turn_both(r, q, turn(&p1, a, n1), turn(&p2, b, n2), false).0.re;
            }
        }
        (axis.value(i as f64), sum)
    });
    let mixed = kind == ExperimentKind::Hsqc && edited == Some(true);
    let (flip, sign) = decide_sign(areas, low_field(kind, edited, axis), mixed);
    let mut p1 = p1;
    if flip {
        if direct_turns {
            p2.phase0 += 180.0;
        } else if indirect_turns {
            p1.phase0 += 180.0;
        }
    }
    p1.phase0 = wrap(p1.phase0);
    p2.phase0 = wrap(p2.phase0);
    Ok(AutoPhase { dims: vec![p1, p2], sign })
}

fn region(trace: &[C64], centre: usize, sigma: f64) -> Region {
    let magnitude = |k: usize| trace[k].norm();
    let half = magnitude(centre) / 2.0;
    let left = (0..centre).rev().take_while(|&k| magnitude(k) > half).count();
    let right = (centre + 1..trace.len()).take_while(|&k| magnitude(k) > half).count();
    let width = (left + right + 1).max(2);
    let reach = (6 * width).clamp(8, trace.len() / 4 + 8);
    let values = around(trace, centre, reach);
    Region::new(centre as f64 / trace.len() as f64, weight(magnitude(centre), sigma), values)
}
