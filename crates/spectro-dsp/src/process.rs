//! From the recorded signal to a spectrum.

use crate::baseline;
use crate::error::{Error, Result};
use crate::predict::Predictor;
use crate::recipe::{Baseline, DimRecipe, Recipe};
use crate::stats::finite;
use crate::transform::{C64, Line, LineSettings, Sampling, choose_size, rotation};
use rayon::prelude::*;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use spectro_io::{Axis, Block, Dataset, Domain, Encoding2D, Experiment, Unit};

/// Largest result this crate produces.
pub const MAX_POINTS: u64 = 1 << 27;

/// Columns gathered at once in the indirect transform, so that whole cache lines are used.
const COLUMNS: usize = 16;

/// Transforms raw 1D or 2D data into a spectrum with ppm axes.
///
/// A 1D result carries the imaginary part (with the sign Bruker uses in `1i`), so the phase can be changed with
/// [`crate::reference::rephase`]. A 2D result holds the real part or the magnitude only; to turn phases of a 2D spectrum
/// keep an [`Unphased`].
pub fn process(data: &Dataset, recipe: &Recipe) -> Result<Dataset> {
    let plan = Plan::new(data, recipe, false)?;
    match &plan.indirect {
        None => {
            let line = plan.direct_only(data);
            Ok(finish_1d(line, plan.axes, &data.experiment, plan.remarks, recipe))
        }
        Some(indirect) => {
            let rows = plan.rows(data);
            let (m1, m2) = (recipe.dims[0].magnitude, recipe.dims[1].magnitude);
            let (n1, n2) = (indirect.line.size, plan.direct.size);
            let mut columns = vec![0.0f64; n1 * n2];
            indirect.run(&rows, n2, &mut columns, |r, q, out| {
                for ((o, r), q) in out.iter_mut().zip(r).zip(q) {
                    *o = combine(*r, *q, m1, m2, indirect.scheme.is_single());
                }
            });
            Ok(finish_2d(columns, plan.axes, &data.experiment, plan.remarks, recipe.baseline))
        }
    }
}

/// How rows of the indirect dimension belong together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scheme {
    /// Each row stands alone and stays complex in the direct unit only: no sign discrimination by pairs.
    Single,
    /// Each row stands alone, real modulation (TPPI, QSEQ).
    SingleReal,
    /// Cosine and sine row.
    Pair,
    /// Cosine and sine row, every second pair negative.
    PairAlternating,
    /// Echo and antiecho row.
    EchoAntiecho,
    /// Every row is a spectrum of its own and stays one.
    Series,
}

/// Scheme, sampling, signals measured, signals with those predicted, points of the spectrum.
type SlowPlan = (Scheme, Sampling, usize, usize, usize);

impl Scheme {
    /// The slow dimension has no imaginary part of its own.
    fn is_single(self) -> bool {
        matches!(self, Self::Single | Self::Series)
    }
}

struct Indirect {
    line: Line,
    scheme: Scheme,
    /// Points that were measured; the rest up to `line.used` is predicted.
    measured: usize,
}

struct Plan {
    direct: Line,
    indirect: Option<Indirect>,
    axes: Vec<Axis>,
    remarks: Vec<String>,
}

/// Spectral width in Hz. Without it the time from one stored value to the next must do, of which two belong to one complex
/// point if `halves` is set (real sampling, pairs of rows).
fn width_of(axis: &Axis, halves: bool) -> f64 {
    match axis.width_hz {
        Some(w) if w.is_finite() && w > 0.0 => w,
        _ => 1.0 / axis.step.abs().max(1e-12) / if halves { 2.0 } else { 1.0 },
    }
}

/// Axis of the spectrum with `size` points that belongs to a recorded axis.
fn frequency_axis(axis: &Axis, width: f64, size: usize) -> Axis {
    if axis.width_hz.is_none() && axis.unit == Unit::Points {
        // Nobody knows how far the points lie apart: a scale in Hz would be made up.
        let mut out = Axis::new(size, Domain::Frequency, Unit::Points, 0.0, 1.0);
        out.nucleus = axis.nucleus.clone();
        out.reference_mhz = axis.reference_mhz;
        return out;
    }
    let centre = axis.centre_ppm.filter(|c| c.is_finite());
    let mhz = axis.reference_mhz.filter(|f| f.is_finite() && *f > 0.0);
    let (unit, scale, middle) = match (centre, mhz) {
        (Some(c), Some(f)) => (Unit::Ppm, 1.0 / f, c),
        _ => (Unit::Hertz, 1.0, 0.0),
    };
    let step = -width / size as f64 * scale;
    let mut out = Axis::new(size, Domain::Frequency, unit, middle - (size / 2) as f64 * step, step);
    out.nucleus = axis.nucleus.clone();
    out.reference_mhz = axis.reference_mhz;
    out.width_hz = Some(width);
    out.centre_ppm = axis.centre_ppm;
    out
}

impl Plan {
    fn new(data: &Dataset, recipe: &Recipe, unphased: bool) -> Result<Self> {
        let dimensions = data.axes.len();
        if !(1..=2).contains(&dimensions) {
            return Err(Error::Dimensions(dimensions));
        }
        if data.axes.iter().any(|a| a.size == 0) || data.block.re.is_empty() {
            return Err(Error::Empty);
        }
        if !data.is_consistent() {
            return Err(Error::Inconsistent);
        }
        if data.axes.iter().any(|a| a.domain != Domain::Time) {
            return Err(Error::NotTime);
        }
        if recipe.dims.len() != dimensions {
            let (is, wanted) = (recipe.dims.len(), dimensions);
            return Err(Error::Setting(format!("settings for {is} dimensions, data with {wanted}")));
        }
        let gaps = data.axes[0].sampling.as_ref().is_some_and(|s| s.positions.iter().copied().ne(0..s.grid));
        if dimensions == 2 && (data.experiment.non_uniform || gaps) {
            return Err(Error::NonUniform);
        }
        recipe.dims.iter().try_for_each(DimRecipe::check)?;

        let mut remarks = data.remarks.clone();
        let odd = |v: &[f64]| v.iter().any(|x| !x.is_finite());
        if odd(&data.block.re) || data.block.im.as_deref().is_some_and(odd) {
            remarks.push("Some recorded values are not numbers; they count as zero.".into());
        }

        let mut planner = FftPlanner::new();
        let (direct_axis, direct_recipe) = (&data.axes[dimensions - 1], &recipe.dims[dimensions - 1]);
        let sampling = match (&data.block.im, direct_axis.encoding) {
            (Some(_), _) => Sampling::Complex,
            // the positions would be a guess
            (None, Some(Encoding2D::Qf)) => return Err(Error::SingleDetector),
            (None, Some(Encoding2D::Tppi)) => Sampling::Real,
            (None, _) => Sampling::RealUnsigned,
        };
        let n2 = choose_size(direct_recipe.size, sampling.complex_points(direct_axis.size));
        let mut slow = || -> Result<Option<SlowPlan>> {
            if dimensions < 2 {
                return Ok(None);
            }
            let (axis, r) = (&data.axes[0], &recipe.dims[0]);
            let (scheme, sampling) = match axis.encoding {
                _ if axis.unit == Unit::Rows => (Scheme::Series, Sampling::Complex),
                None | Some(Encoding2D::Qf) => (Scheme::Single, Sampling::ComplexMirrored),
                Some(Encoding2D::Tppi) => (Scheme::SingleReal, Sampling::Real),
                Some(Encoding2D::Qsec) => (Scheme::SingleReal, Sampling::RealUnsigned),
                Some(Encoding2D::States) => (Scheme::Pair, Sampling::Complex),
                Some(Encoding2D::StatesTppi) => (Scheme::PairAlternating, Sampling::Complex),
                Some(Encoding2D::EchoAntiecho) => (Scheme::EchoAntiecho, Sampling::Complex),
            };
            let paired = matches!(scheme, Scheme::Pair | Scheme::PairAlternating | Scheme::EchoAntiecho);
            let mut available = axis.size;
            if paired {
                if axis.size < 2 {
                    return Err(Error::Setting("the indirect dimension needs pairs of signals".into()));
                }
                if axis.size % 2 == 1 {
                    remarks.push("The last signal of the indirect dimension has no partner and was left out.".into());
                }
                available = axis.size / 2;
            }
            // settings count signals as they were recorded
            let count = |signals: usize| if paired { signals.div_ceil(2) } else { signals };
            if scheme == Scheme::Series {
                return Ok(Some((scheme, sampling, available, available, available)));
            }
            let measured = r.points.map_or(available, |p| count(p).clamp(1, available));
            let total = r.predict.map_or(measured, |p| count(p).clamp(measured, 8 * measured));
            if total > measured {
                let (from, to) = if paired { (2 * measured, 2 * total) } else { (measured, total) };
                remarks.push(format!(
                    "The indirect dimension was extended from {from} to {to} signals by linear prediction."
                ));
            }
            let size = choose_size(r.size, sampling.complex_points(total));
            Ok(Some((scheme, sampling, measured, total, size)))
        };
        let indirect = slow()?;
        if direct_recipe.predict.is_some() {
            return Err(Error::Setting("linear prediction is meant for the indirect dimension".into()));
        }
        let points = n2 as u64 * indirect.as_ref().map_or(1, |i| i.4 as u64);
        if points > MAX_POINTS || n2 as u64 > MAX_POINTS / 2 {
            return Err(Error::TooLarge { points, limit: MAX_POINTS });
        }
        let direct_width = width_of(direct_axis, sampling.is_real());
        let group_delay = direct_axis.group_delay.filter(|d| d.is_finite() && *d > 0.0 && *d < direct_axis.size as f64);
        let direct = Line::new(
            &LineSettings {
                recipe: direct_recipe,
                size: n2,
                available: direct_recipe.points.map_or(direct_axis.size, |p| p.clamp(1, direct_axis.size)),
                sampling,
                width: direct_width,
                group_delay: group_delay.unwrap_or(0.0),
                unphased,
            },
            &mut planner,
        );
        let mut axes = vec![frequency_axis(direct_axis, direct_width, n2)];
        let indirect = indirect.map(|(scheme, sampling, measured, total, size)| {
            let width = width_of(&data.axes[0], !scheme.is_single());
            axes.insert(
                0,
                match scheme {
                    Scheme::Series => data.axes[0].clone(),
                    _ => frequency_axis(&data.axes[0], width, size),
                },
            );
            let recipe = &recipe.dims[0];
            let settings = LineSettings { recipe, size, available: total, sampling, width, group_delay: 0.0, unphased };
            Indirect { line: Line::new(&settings, &mut planner), scheme, measured }
        });
        Ok(Self { direct, indirect, axes, remarks })
    }

    /// Transform along the direct dimension, row after row.
    fn rows(&self, data: &Dataset) -> Vec<C64> {
        let (points, n2) = (data.axes[data.axes.len() - 1].size, self.direct.size);
        let count = data.block.re.len() / points;
        let mut rows = vec![C64::default(); count * n2];
        rows.par_chunks_mut(n2).enumerate().for_each_init(
            || self.direct.work(),
            |work, (i, out)| {
                let re = &data.block.re[i * points..(i + 1) * points];
                match data.block.im.as_ref().map(|im| &im[i * points..(i + 1) * points]) {
                    Some(im) => self.direct.run(|k| C64::new(finite(re[k]), finite(im[k])), work, out),
                    None => self.direct.run(|k| C64::new(finite(re[k]), 0.0), work, out),
                }
            },
        );
        rows
    }

    fn direct_only(&self, data: &Dataset) -> Vec<C64> {
        self.rows(data)
    }
}

impl Indirect {
    /// Transforms all columns. `out` gets one column after the other; `finish` receives the values that are real (`r`) and
    /// imaginary (`q`) in the direct dimension, both complex in the indirect one. For [`Scheme::Single`] `q` is zero.
    fn run<T: Send>(&self, rows: &[C64], n2: usize, out: &mut [T], finish: impl Fn(&[C64], &[C64], &mut [T]) + Sync) {
        let n1 = self.line.size;
        let per_point = if matches!(self.scheme, Scheme::Single | Scheme::SingleReal | Scheme::Series) { 1 } else { 2 };
        let measured = self.measured.min(self.line.used);
        let taken = measured * per_point;
        let zero = C64::default();
        out.par_chunks_mut(n1 * COLUMNS).enumerate().for_each_init(
            || {
                let gathered = vec![zero; taken * COLUMNS];
                (
                    self.line.work(),
                    gathered,
                    vec![zero; self.line.used],
                    vec![zero; n1],
                    vec![zero; n1],
                    Predictor::default(),
                )
            },
            |(work, gathered, series, r, q, predictor), (block, out)| {
                let first = block * COLUMNS;
                let width = (n2 - first).min(COLUMNS);
                for k in 0..taken {
                    gathered[k * COLUMNS..k * COLUMNS + width]
                        .copy_from_slice(&rows[k * n2 + first..k * n2 + first + width]);
                }
                for (j, out) in out.chunks_mut(n1).enumerate() {
                    let row = |k: usize| gathered[k * COLUMNS + j];
                    // fills the series, continues it if wanted
                    let mut load = |series: &mut Vec<C64>, value: &dyn Fn(usize) -> C64| {
                        for (k, s) in series[..measured].iter_mut().enumerate() {
                            *s = value(k);
                        }
                        predictor.extend(series, measured);
                    };
                    match self.scheme {
                        Scheme::Series => r.iter_mut().enumerate().for_each(|(k, r)| *r = row(k)),
                        Scheme::Single => {
                            load(series, &row);
                            self.line.run(|k| series[k], work, r);
                        }
                        Scheme::SingleReal => {
                            load(series, &row);
                            self.line.run_two_real(|k| series[k], work, r, q);
                        }
                        Scheme::Pair | Scheme::PairAlternating | Scheme::EchoAntiecho => {
                            // cosine and sine part of a point
                            let pair = |k: usize| -> (C64, C64) {
                                let (a, b) = (row(2 * k), row(2 * k + 1));
                                match self.scheme {
                                    Scheme::EchoAntiecho => {
                                        let sum = a + b;
                                        (C64::new(-sum.im, sum.re), b - a)
                                    }
                                    Scheme::PairAlternating if k % 2 == 1 => (-a, -b),
                                    _ => (a, b),
                                }
                            };
                            load(series, &|k| {
                                let (c, s) = pair(k);
                                C64::new(c.re, s.re)
                            });
                            self.line.run(|k| series[k], work, r);
                            load(series, &|k| {
                                let (c, s) = pair(k);
                                C64::new(c.im, s.im)
                            });
                            self.line.run(|k| series[k], work, q);
                        }
                    }
                    finish(r, q, out);
                }
            },
        );
    }
}

/// One number from the four parts of a point.
pub(crate) fn combine(r: C64, q: C64, magnitude1: bool, magnitude2: bool, single: bool) -> f64 {
    if single {
        return if magnitude1 || magnitude2 { r.norm() } else { r.re };
    }
    match (magnitude1, magnitude2) {
        (false, false) => r.re,
        (false, true) => r.re.hypot(q.re),
        (true, false) => r.norm(),
        (true, true) => (r.norm_sqr() + q.norm_sqr()).sqrt(),
    }
}

fn finish_1d(
    line: Vec<C64>,
    axes: Vec<Axis>,
    experiment: &Experiment,
    remarks: Vec<String>,
    recipe: &Recipe,
) -> Dataset {
    let block = if recipe.dims[0].magnitude {
        Block { re: line.iter().map(|z| z.norm()).collect(), im: None }
    } else {
        Block { re: line.iter().map(|z| z.re).collect(), im: Some(line.iter().map(|z| -z.im).collect()) }
    };
    let mut data = Dataset { remarks, ..Dataset::new(axes, block, experiment.clone()) };
    baseline::subtract(&mut data.block.re, recipe.baseline);
    data
}

fn finish_2d(
    mut columns: Vec<f64>,
    axes: Vec<Axis>,
    experiment: &Experiment,
    remarks: Vec<String>,
    correction: Baseline,
) -> Dataset {
    let (n1, n2) = (axes[0].size, axes[1].size);
    // From one spectrum of a series to the next there is no baseline.
    if correction != Baseline::None && axes[0].unit != Unit::Rows {
        columns.par_chunks_mut(n1).for_each(|c| {
            baseline::subtract(c, correction);
        });
    }
    let mut re = transpose(&columns, n1, n2);
    drop(columns);
    if correction != Baseline::None {
        re.par_chunks_mut(n2).for_each(|r| {
            baseline::subtract(r, correction);
        });
    }
    Dataset { remarks, ..Dataset::new(axes, Block::real(re), experiment.clone()) }
}

/// `n2` columns of `n1` values each to rows.
fn transpose(columns: &[f64], n1: usize, n2: usize) -> Vec<f64> {
    const ROWS: usize = 32;
    let mut out = vec![0.0; n1 * n2];
    out.par_chunks_mut(n2 * ROWS).enumerate().for_each(|(block, out)| {
        let first = block * ROWS;
        let height = out.len() / n2;
        for (j, column) in columns.chunks_exact(n1).enumerate() {
            for (i, v) in column[first..first + height].iter().enumerate() {
                out[i * n2 + j] = *v;
            }
        }
    });
    out
}

/// A transformed spectrum with all its parts, so that phases can be found and changed without a new transform.
///
/// Holds 16 bytes per point in 2D; a matrix of 2048 × 2048 needs 67 MB.
#[derive(Debug, Clone)]
pub struct Unphased {
    axes: Vec<Axis>,
    experiment: Experiment,
    remarks: Vec<String>,
    pub(crate) parts: Parts,
}

#[derive(Debug, Clone)]
pub(crate) enum Parts {
    One(Vec<C64>),
    /// Column after column; `[r, q]` as in [`Indirect::run`]. `single`: `q` is empty of meaning.
    Two {
        points: Vec<[Complex<f32>; 2]>,
        single: bool,
    },
}

impl Unphased {
    /// Transforms the data; the phases of the recipe are ignored here.
    pub fn new(data: &Dataset, recipe: &Recipe) -> Result<Self> {
        let plan = Plan::new(data, recipe, true)?;
        let parts = match &plan.indirect {
            None => Parts::One(plan.direct_only(data)),
            Some(indirect) => {
                let rows = plan.rows(data);
                let (n1, n2) = (indirect.line.size, plan.direct.size);
                let mut points = vec![[Complex::<f32>::default(); 2]; n1 * n2];
                let small = |z: &C64| Complex::new(z.re as f32, z.im as f32);
                indirect.run(&rows, n2, &mut points, |r, q, out| {
                    for ((o, r), q) in out.iter_mut().zip(r).zip(q) {
                        *o = [small(r), small(q)];
                    }
                });
                Parts::Two { points, single: indirect.scheme.is_single() }
            }
        };
        Ok(Self { axes: plan.axes, experiment: data.experiment.clone(), remarks: plan.remarks, parts })
    }

    pub fn axes(&self) -> &[Axis] {
        &self.axes
    }

    pub fn experiment(&self) -> &Experiment {
        &self.experiment
    }

    /// The spectrum with the phases, magnitude settings and baseline of the recipe. Windows and sizes are not looked at.
    pub fn phased(&self, recipe: &Recipe) -> Result<Dataset> {
        if recipe.dims.len() != self.axes.len() {
            return Err(Error::Setting("settings do not match the number of dimensions".into()));
        }
        recipe.dims.iter().try_for_each(DimRecipe::check)?;
        let turn = |d: &DimRecipe, size: usize| rotation(size, d.phase0, d.phase1, d.pivot, 0.0);
        match &self.parts {
            Parts::One(line) => {
                let turned = turn(&recipe.dims[0], line.len());
                let line = line.iter().zip(&turned).map(|(z, r)| z * r).collect();
                Ok(finish_1d(line, self.axes.clone(), &self.experiment, self.remarks.clone(), recipe))
            }
            Parts::Two { points, single } => {
                let (d1, d2) = (&recipe.dims[0], &recipe.dims[1]);
                let (n1, n2) = (self.axes[0].size, self.axes[1].size);
                let (t1, t2) = (turn(d1, n1), turn(d2, n2));
                let mut columns = vec![0.0f64; n1 * n2];
                columns.par_chunks_mut(n1).zip(points.par_chunks(n1)).zip(&t2).for_each(|((out, points), t2)| {
                    for ((o, [r, q]), t1) in out.iter_mut().zip(points).zip(&t1) {
                        let r = C64::new(f64::from(r.re), f64::from(r.im));
                        let q = C64::new(f64::from(q.re), f64::from(q.im));
                        let (r, q) = turn_both(r, q, *t1, *t2, *single);
                        *o = combine(r, q, d1.magnitude, d2.magnitude, *single);
                    }
                });
                Ok(finish_2d(columns, self.axes.clone(), &self.experiment, self.remarks.clone(), recipe.baseline))
            }
        }
    }
}

/// Applies the rotations of both dimensions to one point.
pub(crate) fn turn_both(r: C64, q: C64, t1: C64, t2: C64, single: bool) -> (C64, C64) {
    if single {
        (r * t2 * t1, q)
    } else {
        // t2 acts on the pair (r, q), which are real and imaginary part of the direct dimension
        ((r * t2.re - q * t2.im) * t1, (q * t2.re + r * t2.im) * t1)
    }
}
