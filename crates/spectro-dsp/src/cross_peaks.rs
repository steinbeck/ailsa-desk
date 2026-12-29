//! Cross-peaks of a 2D spectrum, searched freely or at known positions.
//!
//! A free search in an HMBC gives thousands of maxima: noise, streaks of t1 noise, feet of the methyl signals. An expert looks
//! only where a carbon line and a proton signal cross. [`guided`] does the same: it takes the positions known from the 1D spectra
//! and HSQC, collects what lies on each crossing into one proposal, names other crossings that fit as well, and recognises one-bond
//! satellites, which sit symmetrically at half the coupling constant on both sides of a proton and may fall onto another one.

use crate::error::{Error, Result};
use crate::noise::{self, Noise2d};
use crate::peaks::{Sign, hertz_per_point};
use crate::slices::matrix_axes;
use crate::stats::{median, parabola};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spectro_io::{Axis, Dataset};
use std::collections::{BTreeMap, HashMap};

/// Index into [`Guide::f1`] and into [`Guide::f2`].
pub type Crossing = (usize, usize);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossOptions {
    /// Smallest height in standard deviations of the overall noise.
    pub min_snr: f64,
    pub sign: Sign,
    /// Real resolution in axis units (ppm), slowest dimension first; see [`crate::resolution::measured`]. Measured from the
    /// width of the strongest cross-peaks if not given.
    pub resolution: Option<[f64; 2]>,
    /// Lines of one multiplet are at most so far apart in the direct dimension.
    pub merge_hz: f64,
    /// Keep only so many, the highest.
    pub limit: usize,
}

impl Default for CrossOptions {
    fn default() -> Self {
        Self { min_snr: 6.0, sign: Sign::Both, resolution: None, merge_hz: 20.0, limit: 5000 }
    }
}

/// Reasons to look twice at a cross-peak.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "hint", rename_all = "snake_case")]
pub enum CrossHint {
    /// One of the two lines at ± half a one-bond coupling around the proton at `of`, bound to this very carbon. Not a long-range
    /// correlation.
    Satellite { of: f64, j_hz: f64 },
    /// Does not stand out from the noise of its own column or row (t1 noise of a strong signal).
    Streak,
    /// On the diagonal of a homonuclear spectrum.
    Diagonal,
    /// On the foot or a side lobe of a much stronger cross-peak at `beside` in the indirect dimension, in the same column.
    /// `ratio` is its height relative to that one.
    Foot { beside: f64, ratio: f64 },
    /// No maximum of its own, only a bulge on the side of a stronger cross-peak at `beside` in the indirect dimension.
    Bulge { beside: f64 },
}

/// One maximum of the matrix.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Maximum {
    pub at: [f64; 2],
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossPeak {
    /// Position in axis units, slowest dimension first: `[13C, 1H]`. For several merged lines the centre weighted by height, without low
    /// ones further away than a multiplet is wide.
    pub at: [f64; 2],
    /// Height of the highest line, with sign.
    pub height: f64,
    /// Compared with the noise of the whole matrix.
    pub snr: f64,
    /// Compared with the noise of the row and column it lies in, whichever is larger.
    pub local_snr: f64,
    /// The separate maxima, highest first.
    pub lines: Vec<Maximum>,
    pub hints: Vec<CrossHint>,
}

/// Outcome of a search, with what was left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossPeaks {
    /// Highest first.
    pub peaks: Vec<CrossPeak>,
    /// Maxima above the threshold before merging.
    pub maxima: usize,
    /// Peaks left out because of the limit.
    pub left_out: usize,
}

struct Matrix<'a> {
    f1: &'a Axis,
    f2: &'a Axis,
    values: &'a [f64],
    noise: Noise2d,
}

/// A single maximum of the matrix.
#[derive(Debug, Clone, Copy)]
struct Spot {
    row: usize,
    column: usize,
    /// Interpolated indices.
    index: [f64; 2],
    height: f64,
}

impl Matrix<'_> {
    fn get(&self, i: usize, j: usize) -> f64 {
        self.values[i * self.f2.size + j]
    }

    /// Height above the middle of the noise, positive or negative.
    fn above(&self, i: usize, j: usize) -> f64 {
        self.get(i, j) - self.noise.overall.offset
    }

    fn position(&self, index: [f64; 2]) -> [f64; 2] {
        [self.f1.value(index[0]), self.f2.value(index[1])]
    }

    fn local_snr(&self, s: &Spot) -> f64 {
        self.noise.at(s.row, s.column).ratio(s.height)
    }

    fn spots(&self, min_snr: f64, sign: Sign) -> Vec<Spot> {
        let (n1, n2) = (self.f1.size, self.f2.size);
        let least = min_snr * self.noise.overall.sigma;
        let offset = self.noise.overall.offset;
        let row = |i: usize| &self.values[i * n2..(i + 1) * n2];
        (1..n1.saturating_sub(1))
            .into_par_iter()
            .flat_map_iter(|i| {
                let (up, here, down) = (row(i - 1), row(i), row(i + 1));
                let mut found = Vec::new();
                for j in 1..n2.saturating_sub(1) {
                    let v = here[j] - offset;
                    if v.is_nan() || v.abs() < least {
                        continue;
                    }
                    let s = v.signum();
                    if (s > 0.0 && sign == Sign::Negative) || (s < 0.0 && sign == Sign::Positive) {
                        continue;
                    }
                    let v = v * s;
                    let lower = |w: f64| s * (w - offset) < v;
                    let not_higher = |w: f64| s * (w - offset) <= v;
                    // of equal neighbours the last one counts
                    let top = lower(here[j + 1])
                        && not_higher(here[j - 1])
                        && down[j - 1..=j + 1].iter().all(|w| lower(*w))
                        && up[j - 1..=j + 1].iter().all(|w| not_higher(*w));
                    if top {
                        let (o1, h1) = parabola(up[j], here[j], down[j]);
                        let (o2, h2) = parabola(here[j - 1], here[j], here[j + 1]);
                        let height = h1 + h2 - here[j];
                        found.push(Spot { row: i, column: j, index: [i as f64 + o1, j as f64 + o2], height });
                    }
                }
                found
            })
            .collect()
    }

    /// Full widths at half height in points, median over the strongest spots.
    fn widths(&self, spots: &[Spot]) -> [f64; 2] {
        let mut strongest: Vec<&Spot> = spots.iter().collect();
        strongest.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
        strongest.truncate(30);
        // maxima of noise and of streaks are one or two points wide and say nothing about the lines
        let highest = strongest.first().map_or(0.0, |s| s.height.abs());
        let clear = |s: &&&Spot| s.height.abs() >= 0.02 * highest && self.local_snr(s) >= 10.0;
        let lines: Vec<&Spot> = strongest.iter().filter(clear).copied().collect();
        let strongest = if lines.is_empty() { strongest } else { lines };
        let (mut w1, mut w2) = (Vec::new(), Vec::new());
        for s in strongest {
            let half = (s.height - self.noise.overall.offset).abs() / 2.0;
            let reach = |step: &dyn Fn(usize) -> Option<(usize, usize)>| {
                (1..200).take_while(|k| step(*k).is_some_and(|(i, j)| self.above(i, j).abs() > half)).count()
            };
            let (i, j, n1, n2) = (s.row, s.column, self.f1.size, self.f2.size);
            let up = reach(&|k| i.checked_sub(k).map(|a| (a, j)));
            let down = reach(&|k| (i + k < n1).then_some((i + k, j)));
            let left = reach(&|k| j.checked_sub(k).map(|a| (i, a)));
            let right = reach(&|k| (j + k < n2).then_some((i, j + k)));
            w1.push((up + down + 1) as f64);
            w2.push((left + right + 1) as f64);
        }
        [median(&mut w1).max(1.0), median(&mut w2).max(1.0)]
    }

    fn homonuclear(&self) -> bool {
        self.f1.nucleus.is_some() && self.f1.nucleus == self.f2.nucleus
    }
}

fn prepare(data: &Dataset) -> Result<Matrix<'_>> {
    let (f1, f2) = matrix_axes(data)?;
    let noise = noise::matrix(data)?;
    Ok(Matrix { f1, f2, values: &data.block.re, noise })
}

/// Finds all cross-peaks above a threshold and merges the lines of a multiplet. Meant for HSQC and COSY; for HMBC see [`guided`].
pub fn pick(data: &Dataset, options: &CrossOptions) -> Result<CrossPeaks> {
    let m = prepare(data)?;
    if m.noise.overall.sigma <= 0.0 {
        return Ok(CrossPeaks { peaks: vec![], maxima: 0, left_out: 0 });
    }
    let mut spots = m.spots(options.min_snr, options.sign);
    let maxima = spots.len();
    spots.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
    let widths = m.widths(&spots);
    let near1 = options.resolution.map_or(widths[0], |r| (r[0] / m.f1.step.abs()).max(widths[0] * 0.5)).max(1.0);
    let near2 = (options.merge_hz / hertz_per_point(m.f2)).max(widths[1]);
    // A cell list keeps this linear: only neighbouring cells can hold a partner.
    let cell = |s: &Spot| ((s.index[0] / near1) as i64, (s.index[1] / near2) as i64);
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut group_of = vec![usize::MAX; spots.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (k, s) in spots.iter().enumerate() {
        let (a, b) = cell(s);
        let mut joined = None;
        for da in -1..=1 {
            for db in -1..=1 {
                for &o in cells.get(&(a + da, b + db)).into_iter().flatten() {
                    let other = &spots[o];
                    let lead = &spots[groups[group_of[o]][0]];
                    if other.height * s.height > 0.0
                        && (lead.index[0] - s.index[0]).abs() <= near1
                        && (other.index[1] - s.index[1]).abs() <= near2
                    {
                        joined = Some(joined.map_or(group_of[o], |g: usize| g.min(group_of[o])));
                    }
                }
            }
        }
        let g = joined.unwrap_or_else(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[g].push(k);
        group_of[k] = g;
        cells.entry((a, b)).or_default().push(k);
    }
    let left_out = groups.len().saturating_sub(options.limit);
    groups.truncate(options.limit);
    let peaks = groups
        .iter()
        .map(|g| {
            let members: Vec<Spot> = g.iter().map(|k| spots[*k]).collect();
            let mut peak = m.merged(&members);
            if peak.local_snr < options.min_snr {
                peak.hints.push(CrossHint::Streak);
            }
            if m.homonuclear() && m.on_diagonal(peak.at, near1, near2) {
                peak.hints.push(CrossHint::Diagonal);
            }
            peak
        })
        .collect();
    Ok(CrossPeaks { peaks, maxima, left_out })
}

impl Matrix<'_> {
    fn on_diagonal(&self, at: [f64; 2], near1: f64, near2: f64) -> bool {
        (at[0] - at[1]).abs() <= (near1 * self.f1.step.abs()).max(near2 * self.f2.step.abs())
    }

    /// Whether each line of a cross-peak lies in the column of a much stronger one, `reach` or less away in the indirect
    /// dimension. The first side lobe of a truncated signal has a fifth of the height, further ones and feet less.
    fn foot(&self, peak: &CrossPeak, spots: &[Spot], reach: f64, width: f64) -> Option<CrossHint> {
        let offset = self.noise.overall.offset;
        let mut answer = None;
        for line in &peak.lines {
            let strongest = spots
                .iter()
                .map(|s| (self.position(s.index), (s.height - offset).abs()))
                .filter(|(at, _)| (at[1] - line.at[1]).abs() <= width && (at[0] - line.at[0]).abs() <= reach)
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            let ratio = (peak.height - offset).abs() / strongest.1;
            if ratio > 0.2 {
                return None;
            }
            answer = Some(CrossHint::Foot { beside: strongest.0[0], ratio });
        }
        answer
    }

    /// One cross-peak from its lines, the highest first.
    fn merged(&self, members: &[Spot]) -> CrossPeak {
        let offset = self.noise.overall.offset;
        let (mut sum, mut weight) = ([0.0; 2], 0.0);
        // Low maxima count only as near as the outer lines of a multiplet can be. Further away they are noise beside a strong line, and
        // many of them would drag the centre away.
        let highest = members.first().map_or(0.0, |s| (s.height - offset).abs());
        let near = 25.0 / hertz_per_point(self.f2).max(1e-9);
        let counts =
            |s: &&Spot| (s.height - offset).abs() >= 0.25 * highest || (s.index[1] - members[0].index[1]).abs() <= near;
        for s in members.iter().filter(counts) {
            let w = (s.height - offset).abs();
            sum[0] += w * s.index[0];
            sum[1] += w * s.index[1];
            weight += w;
        }
        let top = &members[0];
        CrossPeak {
            at: self.position([sum[0] / weight.max(1e-300), sum[1] / weight.max(1e-300)]),
            height: top.height,
            snr: self.noise.overall.ratio(top.height),
            local_snr: members.iter().map(|s| self.local_snr(s)).fold(0.0, f64::max),
            lines: members.iter().map(|s| Maximum { at: self.position(s.index), height: s.height }).collect(),
            hints: Vec::new(),
        }
    }
}

/// A position known from another spectrum.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub ppm: f64,
    /// Half the extent of the multiplet, from its middle to its outer lines; 0 for a single line.
    pub half_width: f64,
    /// Largest distance at which a maximum still counts as belonging here, on top of `half_width`. Chosen from the real
    /// resolution and the line width if not given.
    pub tolerance: Option<f64>,
}

impl Known {
    pub fn line(ppm: f64) -> Self {
        Self { ppm, half_width: 0.0, tolerance: None }
    }

    pub fn multiplet(ppm: f64, half_width: f64) -> Self {
        Self { ppm, half_width, tolerance: None }
    }
}

/// Where to look.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    /// Positions in the indirect dimension (13C lines).
    pub f1: Vec<Known>,
    /// Positions in the direct dimension (1H signals).
    pub f2: Vec<Known>,
    /// Pairs of indices (`f1`, `f2`) joined by one bond, from the HSQC. With them, satellites are looked for only where they
    /// can be; without, around every proton.
    pub one_bond: Vec<Crossing>,
}

/// A cross-peak at a crossing of known positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// Index into [`Guide::f1`] and [`Guide::f2`]: the nearest crossing.
    pub f1: usize,
    pub f2: usize,
    pub peak: CrossPeak,
    /// Other crossings within the tolerance, nearest first. Not decided here.
    pub alternatives: Vec<Crossing>,
}

/// A pair of one-bond satellites. The splitting is a measurement of its own: more than 190 Hz speaks for a furan or another
/// electron-poor sp2 CH.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SatellitePair {
    pub f1: usize,
    pub f2: usize,
    pub j_hz: f64,
    /// Positions of the two strongest lines in the direct dimension.
    pub at: [f64; 2],
    /// All lines that have a partner on the other side; more than two if the proton is a multiplet.
    pub lines: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedPeaks {
    /// Sorted by crossing.
    pub proposals: Vec<Proposal>,
    pub satellites: Vec<SatellitePair>,
    /// Maxima above the threshold that lie on no crossing: how many, and the strongest as peaks.
    pub elsewhere: usize,
    pub strongest_elsewhere: Vec<CrossPeak>,
    /// The strongest of them that are neither a streak nor the side lobe or foot of a stronger peak in their column.
    pub clear_elsewhere: Vec<CrossPeak>,
    /// Tolerances used where none was given, in axis units.
    pub tolerance: [f64; 2],
}

/// Known positions within reach of a value, nearest first, with the distance in units of what is allowed.
fn fits(known: &[Known], value: f64, limit: &dyn Fn(&Known) -> f64) -> Vec<(usize, f64)> {
    let mut found: Vec<(usize, f64)> = known
        .iter()
        .enumerate()
        .filter(|(_, k)| (value - k.ppm).abs() <= limit(k))
        .map(|(i, k)| (i, (value - k.ppm).abs() / limit(k)))
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found
}

/// Largest distances from a known position where none are given.
///
/// A maximum is placed much better than the lines are resolved; overlap can move it by about half of a real point. In the direct
/// dimension neighbouring lines of a multiplet matter more, so a full line width is allowed.
fn usual_tolerance(m: &Matrix, widths: [f64; 2], resolution: Option<[f64; 2]>) -> ([f64; 2], [f64; 2]) {
    let steps = [m.f1.step.abs(), m.f2.step.abs()];
    let resolution = resolution.unwrap_or([widths[0] * steps[0] * 0.8, widths[1] * steps[1] * 0.8]);
    let tolerance =
        [(0.6 * resolution[0]).max(steps[0]), (0.5 * resolution[1]).max(0.75 * widths[1] * steps[1]).max(steps[1])];
    (tolerance, resolution)
}

/// Looks for cross-peaks only where known positions cross.
pub fn guided(data: &Dataset, guide: &Guide, options: &CrossOptions) -> Result<GuidedPeaks> {
    let m = prepare(data)?;
    if guide.f1.iter().chain(&guide.f2).any(|k| !k.ppm.is_finite() || !k.half_width.is_finite()) {
        return Err(Error::Setting("a known position is not a number".into()));
    }
    let empty = |tolerance| GuidedPeaks {
        proposals: vec![],
        satellites: vec![],
        elsewhere: 0,
        strongest_elsewhere: vec![],
        clear_elsewhere: vec![],
        tolerance,
    };
    if m.noise.overall.sigma <= 0.0 {
        return Ok(empty([0.0; 2]));
    }
    let mut spots = m.spots(options.min_snr, options.sign);
    spots.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
    let widths = m.widths(&spots);
    let steps = [m.f1.step.abs(), m.f2.step.abs()];
    let (tolerance, resolution) = usual_tolerance(&m, widths, options.resolution);
    let limit1 = |k: &Known| k.half_width.abs() + k.tolerance.unwrap_or(tolerance[0]);
    let limit2 = |k: &Known| k.half_width.abs() + k.tolerance.unwrap_or(tolerance[1]);

    let mut on_crossing: BTreeMap<Crossing, (Vec<Spot>, Vec<Crossing>)> = BTreeMap::new();
    let mut elsewhere = Vec::new();
    for s in &spots {
        let at = m.position(s.index);
        let (c, h) = (fits(&guide.f1, at[0], &limit1), fits(&guide.f2, at[1], &limit2));
        let (Some(first1), Some(first2)) = (c.first(), h.first()) else {
            elsewhere.push(*s);
            continue;
        };
        let entry = on_crossing.entry((first1.0, first2.0)).or_default();
        entry.0.push(*s);
        let mut others: Vec<(f64, (usize, usize))> =
            c.iter().flat_map(|a| h.iter().map(move |b| (a.1 + b.1, (a.0, b.0)))).skip(1).collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, o) in others {
            if o != (first1.0, first2.0) && !entry.1.contains(&o) {
                entry.1.push(o);
            }
        }
    }

    let satellites = find_satellites(&m, guide, &spots, &tolerance, &limit1);
    let mut proposals: Vec<Proposal> = on_crossing
        .into_iter()
        .map(|((f1, f2), (members, alternatives))| Proposal { f1, f2, peak: m.merged(&members), alternatives })
        .collect();
    proposals.extend(bulges(&m, guide, &proposals, options, &tolerance));
    proposals.sort_by_key(|p| (p.f1, p.f2));

    let width2 = widths[1] * steps[1];
    let offset = m.noise.overall.offset;
    for p in &mut proposals {
        let highest = (p.peak.height - offset).abs();
        for s in satellites.iter().filter(|s| s.f1 == p.f1 && s.f2 != p.f2) {
            // every line of some height must be explained, otherwise something real is underneath
            let near = |x: f64| s.lines.iter().any(|a| (a - x).abs() <= tolerance[1].max(width2));
            let of = guide.f2[s.f2].ppm;
            let said = p.peak.hints.iter().any(|h| matches!(h, CrossHint::Satellite { of: o, .. } if *o == of));
            let explained = p.peak.lines.iter().all(|l| near(l.at[1]) || (l.height - offset).abs() < 0.3 * highest);
            if !said && near(p.peak.lines[0].at[1]) && explained {
                p.peak.hints.push(CrossHint::Satellite { of, j_hz: s.j_hz });
            }
        }
        if p.peak.local_snr < options.min_snr {
            p.peak.hints.push(CrossHint::Streak);
        }
        if let Some(hint) = m.foot(&p.peak, &spots, 3.0 * resolution[0], width2) {
            p.peak.hints.push(hint);
        }
        if m.homonuclear() && (p.peak.at[0] - p.peak.at[1]).abs() <= tolerance[0].max(tolerance[1]) {
            p.peak.hints.push(CrossHint::Diagonal);
        }
    }
    let is_satellite = |s: &Spot| {
        let at = m.position(s.index);
        satellites.iter().any(|p| {
            (at[0] - guide.f1[p.f1].ppm).abs() <= limit1(&guide.f1[p.f1])
                && p.lines.iter().any(|a| (a - at[1]).abs() <= width2)
        })
    };
    elsewhere.retain(|s| !is_satellite(s));
    let most = options.limit.min(50);
    let clear =
        |p: &CrossPeak| p.local_snr >= options.min_snr && m.foot(p, &spots, 3.0 * resolution[0], width2).is_none();
    let clear_elsewhere = elsewhere.iter().map(|s| m.merged(&[*s])).filter(clear).take(most).collect();
    let strongest_elsewhere = elsewhere.iter().take(most).map(|s| m.merged(&[*s])).collect();
    let elsewhere = elsewhere.len();
    Ok(GuidedPeaks { proposals, satellites, elsewhere, strongest_elsewhere, clear_elsewhere, tolerance })
}

/// One-bond couplings to expect for a carbon at a shift. The splitting grows with s character and with electronegative neighbours,
/// and so does the shift. The ranges are wide; a cyclopropane (around 160 Hz below 30 ppm) lies outside and is not recognised.
fn one_bond_range(carbon: f64) -> (f64, f64) {
    match carbon {
        c if c < 55.0 => (112.0, 140.0),
        c if c < 100.0 => (125.0, 255.0),
        _ => (145.0, 225.0),
    }
}

/// Pairs of lines of similar height, symmetrical around a proton, at its own carbon.
fn find_satellites(
    m: &Matrix,
    guide: &Guide,
    spots: &[Spot],
    tolerance: &[f64; 2],
    limit1: &dyn Fn(&Known) -> f64,
) -> Vec<SatellitePair> {
    let mhz = hertz_per_point(m.f2) / m.f2.step.abs();
    let candidates: Vec<(usize, usize)> = if guide.one_bond.is_empty() {
        (0..guide.f1.len()).flat_map(|c| (0..guide.f2.len()).map(move |h| (c, h))).collect()
    } else {
        guide.one_bond.iter().copied().filter(|(c, h)| *c < guide.f1.len() && *h < guide.f2.len()).collect()
    };
    let offset = m.noise.overall.offset;
    let mut found: Vec<SatellitePair> = Vec::new();
    for (c, h) in candidates {
        let (carbon, proton) = (&guide.f1[c], &guide.f2[h]);
        let row: Vec<(f64, f64)> = spots
            .iter()
            .map(|s| (m.position(s.index), s.height - offset))
            .filter(|(at, _)| (at[0] - carbon.ppm).abs() <= limit1(carbon))
            .map(|(at, height)| (at[1], height))
            .collect();
        let (least, most) = one_bond_range(carbon.ppm);
        let mut pairs: Vec<(f64, f64, f64)> = Vec::new();
        for (a, high) in row.iter().filter(|(x, _)| *x > proton.ppm) {
            let j_a = 2.0 * (a - proton.ppm) * mhz;
            if !(least - 10.0..most + 10.0).contains(&j_a) {
                continue;
            }
            for (b, low) in row.iter().filter(|(x, _)| *x < proton.ppm) {
                let middle = (a + b) / 2.0;
                let j = (a - b) * mhz;
                let ratio = high / low;
                let off = (middle - proton.ppm).abs() / (tolerance[1] + 0.5 * proton.half_width.abs());
                if off <= 1.0 && (0.4..2.5).contains(&ratio) && (least..most).contains(&j) {
                    // the strongest pair, less so if it is not quite symmetrical
                    pairs.push((high.abs().min(low.abs()) * (1.0 - 0.5 * off), *a, *b));
                }
            }
        }
        let Some(&(_, a, b)) = pairs.iter().max_by(|p, q| p.0.total_cmp(&q.0)) else { continue };
        // a multiplet has several lines on each side; every one needs its own partner
        let extent = 12.0 / mhz;
        let mut lines: Vec<f64> = pairs
            .iter()
            .filter(|p| (p.1 - a).abs() <= extent && (p.2 - b).abs() <= extent)
            .flat_map(|p| [p.1, p.2])
            .collect();
        lines.sort_by(|x, y| y.total_cmp(x));
        lines.dedup();
        found.push(SatellitePair { f1: c, f2: h, j_hz: (a - b) * mhz, at: [a, b], lines });
    }
    found
}

/// Correlations without a maximum of their own because a stronger one is too close in the indirect dimension.
///
/// A single cross-peak is symmetrical along the indirect dimension. If the matrix is more than twice as high at a known position
/// as at the mirrored position on the other side of the neighbour, something else is there.
fn bulges(
    m: &Matrix,
    guide: &Guide,
    proposals: &[Proposal],
    options: &CrossOptions,
    tolerance: &[f64; 2],
) -> Vec<Proposal> {
    let mut found = Vec::new();
    let sigma = m.noise.overall.sigma;
    for p in proposals {
        let line = p.peak.lines[0].at;
        let (centre, column) = (m.f1.index(line[0]), m.f2.index(line[1]).round() as usize);
        if column >= m.f2.size {
            continue;
        }
        for (c, known) in guide.f1.iter().enumerate() {
            let away = m.f1.index(known.ppm) - centre;
            let distance = away.abs() * m.f1.step.abs();
            if c == p.f1 || distance < tolerance[0] || distance > 5.0 * tolerance[0] {
                continue;
            }
            if proposals.iter().any(|q| q.f2 == p.f2 && (q.f1 == c || q.alternatives.contains(&(c, p.f2)))) {
                continue;
            }
            let at = |index: f64| -> Option<f64> {
                let i = index.round();
                (i >= 0.0 && i < m.f1.size as f64).then(|| m.above(i as usize, column))
            };
            let (Some(here), Some(mirrored)) = (at(centre + away), at(centre - away)) else { continue };
            let sign = p.peak.height.signum();
            let (here, mirrored) = (here * sign, mirrored * sign);
            // the neighbour must be the strongest around, or the bulge belongs to something else
            let height = (p.peak.height - m.noise.overall.offset).abs();
            let stronger = |q: &&Proposal| {
                let near = (q.peak.at[0] - known.ppm).abs() <= 6.0 * tolerance[0];
                q.f2 == p.f2 && near && (q.peak.height - m.noise.overall.offset).abs() > height
            };
            if here >= height || proposals.iter().any(|q| stronger(&q)) {
                continue;
            }
            if here > 2.0 * options.min_snr * sigma && here > 2.0 * mirrored.max(0.0) + 3.0 * sigma {
                let index = [(centre + away).round(), column as f64];
                let spot = Spot { row: index[0] as usize, column, index, height: here * sign + m.noise.overall.offset };
                let mut peak = m.merged(&[spot]);
                peak.hints.push(CrossHint::Bulge { beside: line[0] });
                found.push(Proposal { f1: c, f2: p.f2, peak, alternatives: vec![] });
            }
        }
    }
    found
}

/// One side of the diagonal at the crossing of two protons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "side", rename_all = "snake_case")]
pub enum Side {
    Seen {
        peak: CrossPeak,
    },
    /// Nothing that stands out from the noise of its own row and column, but that noise (a streak of t1 noise, usually) could hide a
    /// peak as high as the other one. Speaks neither for nor against the correlation.
    Buried,
    /// Nothing there although it should be visible: a reason for doubt.
    Missing,
}

/// A correlation of two protons in a homonuclear spectrum, both sides of the diagonal taken together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairProposal {
    /// Indices of the two protons, the one at higher shift first.
    pub protons: (usize, usize),
    /// First the side with `protons.0` in the indirect dimension, then its mirror image.
    pub sides: [Side; 2],
    /// Signal-to-noise ratio of the stronger side, against the whole matrix and against its own row and column.
    pub snr: f64,
    pub local_snr: f64,
    /// Other pairs within reach, nearest first. Where both sides are seen each proton was read in the direct dimension, which leaves
    /// fewer of them.
    pub alternatives: Vec<(usize, usize)>,
}

impl PairProposal {
    /// Whether each side shows a peak that stands out from the noise around it.
    pub fn on_both_sides(&self) -> bool {
        self.sides.iter().all(|s| matches!(s, Side::Seen { peak } if !peak.hints.contains(&CrossHint::Streak)))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedPairs {
    pub proposals: Vec<PairProposal>,
    /// Pairs of protons too close to each other: their cross-peak would lie on the diagonal. Nothing can be said about them.
    pub too_close: Vec<(usize, usize)>,
    /// The matrix was made symmetrical by a program. Then both sides are always there and prove nothing.
    pub symmetrised: bool,
    /// Maxima above the threshold on neither a crossing nor the diagonal.
    pub elsewhere: usize,
    pub strongest_elsewhere: Vec<CrossPeak>,
    /// Tolerances used where none was given, in axis units.
    pub tolerance: [f64; 2],
}

/// Looks for correlations between known protons in a COSY, TOCSY, NOESY or ROESY.
///
/// Every correlation appears twice, mirrored at the diagonal. The two sides are read together: each gives the shift of one proton in
/// the direct dimension, where the resolution is better. Which sides are there is reported, not judged.
pub fn guided_pairs(data: &Dataset, protons: &[Known], options: &CrossOptions) -> Result<GuidedPairs> {
    let m = prepare(data)?;
    if !m.homonuclear() {
        return Err(Error::Setting("both dimensions must show the same nucleus".into()));
    }
    if protons.iter().any(|k| !k.ppm.is_finite() || !k.half_width.is_finite()) {
        return Err(Error::Setting("a known position is not a number".into()));
    }
    let mut result = GuidedPairs {
        proposals: vec![],
        too_close: vec![],
        symmetrised: m.is_symmetrical(),
        elsewhere: 0,
        strongest_elsewhere: vec![],
        tolerance: [0.0; 2],
    };
    if m.noise.overall.sigma <= 0.0 {
        return Ok(result);
    }
    let mut spots = m.spots(options.min_snr, options.sign);
    spots.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
    let widths = m.widths(&spots);
    let (tolerance, resolution) = usual_tolerance(&m, widths, options.resolution);
    result.tolerance = tolerance;
    let limit1 = |k: &Known| k.half_width.abs() + k.tolerance.unwrap_or(tolerance[0]);
    let limit2 = |k: &Known| k.half_width.abs() + k.tolerance.unwrap_or(tolerance[1]);
    // The diagonal is as broad as a line in the indirect dimension.
    let diagonal = (1.5 * resolution[0]).max(widths[0] * m.f1.step.abs());
    let is_close = |a: f64, b: f64| (a - b).abs() <= diagonal;
    for i in 0..protons.len() {
        for j in i + 1..protons.len() {
            if is_close(protons[i].ppm, protons[j].ppm) {
                result.too_close.push(ordered(protons, i, j));
            }
        }
    }

    let places: Vec<(Spot, [f64; 2])> =
        spots.iter().map(|s| (*s, m.position(s.index))).filter(|(_, at)| !is_close(at[0], at[1])).collect();
    // what was found for one pair: lines of each side, other readings
    type Found = ([Vec<Spot>; 2], Vec<(usize, usize)>);
    let mut pairs: BTreeMap<(usize, usize), Found> = BTreeMap::new();
    let mut elsewhere: Vec<Spot> = Vec::new();
    for (spot, at) in &places {
        // the mirror image tells the shift of the first proton more precisely
        let mirrored = places
            .iter()
            .map(|(_, other)| (other, (other[0] - at[1]).abs().max((other[1] - at[0]).abs())))
            .filter(|(_, away)| *away <= tolerance[0])
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(other, _)| other[1]);
        let from_mirror = mirrored.map(|x| fits(protons, x, &limit2)).filter(|f| !f.is_empty());
        let first = from_mirror.unwrap_or_else(|| fits(protons, at[0], &limit1));
        let second = fits(protons, at[1], &limit2);
        let mut readings: Vec<(f64, usize, usize)> = first
            .iter()
            .flat_map(|a| second.iter().map(move |b| (a.1 + b.1, a.0, b.0)))
            .filter(|(_, i, j)| i != j && !is_close(protons[*i].ppm, protons[*j].ppm))
            .collect();
        readings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(_, i, j)) = readings.first() else {
            elsewhere.push(*spot);
            continue;
        };
        let pair = ordered(protons, i, j);
        let entry = pairs.entry(pair).or_default();
        entry.0[usize::from(pair.0 != i)].push(*spot);
        for (_, i, j) in &readings[1..] {
            let other = ordered(protons, *i, *j);
            if other != pair && !entry.1.contains(&other) {
                entry.1.push(other);
            }
        }
    }

    let offset = m.noise.overall.offset;
    let width2 = widths[1] * m.f2.step.abs();
    for (pair, (sides, alternatives)) in pairs {
        let peaks = sides.map(|members| {
            (!members.is_empty()).then(|| {
                let mut peak = m.merged(&members);
                if peak.local_snr < options.min_snr {
                    peak.hints.push(CrossHint::Streak);
                }
                if let Some(hint) = m.foot(&peak, &spots, 3.0 * resolution[0], width2) {
                    peak.hints.push(hint);
                }
                peak
            })
        });
        let best = |of: fn(&CrossPeak) -> f64| peaks.iter().flatten().map(of).fold(0.0, f64::max);
        let (snr, local_snr) = (best(|p| p.snr), best(|p| p.local_snr));
        let highest = peaks.iter().flatten().map(|p| (p.height - offset).abs()).fold(0.0, f64::max);
        let place = [(pair.0, pair.1), (pair.1, pair.0)];
        let mut place = place.iter();
        // a maximum of a streak must not pass for the second side of a clear peak
        let streak = |p: &CrossPeak| p.hints.contains(&CrossHint::Streak);
        let clear = peaks.iter().flatten().any(|p| !streak(p));
        let sides = peaks.map(|peak| {
            let at = place.next().map(|(i, j)| (protons[*i].ppm, protons[*j].ppm)).unwrap_or_default();
            match peak {
                Some(peak) if clear && streak(&peak) => Side::Buried,
                Some(peak) => Side::Seen { peak },
                // the two sides of a real correlation may differ by a factor of two in height
                None if highest / 2.0 < options.min_snr * m.noise_near(at, [tolerance[0], tolerance[1]]) => {
                    Side::Buried
                }
                None => Side::Missing,
            }
        });
        result.proposals.push(PairProposal { protons: pair, sides, snr, local_snr, alternatives });
    }
    result.elsewhere = elsewhere.len();
    result.strongest_elsewhere = elsewhere.iter().take(options.limit.min(50)).map(|s| m.merged(&[*s])).collect();
    Ok(result)
}

/// The proton at higher shift first.
fn ordered(protons: &[Known], i: usize, j: usize) -> (usize, usize) {
    match protons[j].ppm.total_cmp(&protons[i].ppm) {
        std::cmp::Ordering::Greater => (j, i),
        std::cmp::Ordering::Less => (i, j),
        std::cmp::Ordering::Equal => (i.min(j), i.max(j)),
    }
}

impl Matrix<'_> {
    /// Largest standard deviation of the noise that applies around a position.
    fn noise_near(&self, at: (f64, f64), reach: [f64; 2]) -> f64 {
        let span = |axis: &Axis, ppm: f64, reach: f64| {
            let (a, b) = (axis.index(ppm - reach), axis.index(ppm + reach));
            let last = axis.size.saturating_sub(1) as f64;
            (a.min(b).floor().clamp(0.0, last) as usize)..=(a.max(b).ceil().clamp(0.0, last) as usize)
        };
        let rows = span(self.f1, at.0, reach[0]).filter_map(|i| self.noise.rows.get(i));
        let columns = span(self.f2, at.1, reach[1]).filter_map(|j| self.noise.columns.get(j));
        rows.chain(columns).map(|n| n.sigma).fold(self.noise.overall.sigma, f64::max)
    }

    /// Whether the matrix equals its mirror image, which no measurement does.
    fn is_symmetrical(&self) -> bool {
        let n = self.f1.size;
        if n != self.f2.size || n < 8 {
            return false;
        }
        let step = (n / 200).max(1);
        let (mut equal, mut all) = (0usize, 0usize);
        for i in (0..n).step_by(step) {
            for j in (i + 1..n).step_by(step) {
                let (a, b) = (self.get(i, j), self.get(j, i));
                if a != 0.0 || b != 0.0 {
                    all += 1;
                    equal += usize::from((a - b).abs() <= 1e-9 * a.abs().max(b.abs()));
                }
            }
        }
        all > 0 && equal * 10 > all * 9
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::noise::tests::gauss;
    use spectro_io::{Block, Domain, Experiment, Unit};

    const SIZE: usize = 512;

    /// A homonuclear matrix from 10 to 0 ppm with noise 1; peaks are given as F1, F2, height.
    fn matrix(peaks: &[(f64, f64, f64)], streaks: &[f64]) -> Dataset {
        let mut axis = Axis::new(SIZE, Domain::Frequency, Unit::Ppm, 10.0, -10.0 / SIZE as f64);
        axis.nucleus = Some("1H".into());
        axis.reference_mhz = Some(300.0);
        let mut re = gauss(SIZE * SIZE, 1.0, 17);
        for &(a, b, height) in peaks {
            for (k, v) in re.iter_mut().enumerate() {
                let (d1, d2) = ((axis.value((k / SIZE) as f64) - a) / 0.05, (axis.value((k % SIZE) as f64) - b) / 0.03);
                *v += height * (-d1 * d1 - d2 * d2).exp();
            }
        }
        for ppm in streaks {
            let column = axis.index(*ppm).round() as usize;
            for (row, v) in gauss(SIZE, 40.0, 5).into_iter().enumerate() {
                re[row * SIZE + column] += v;
            }
        }
        Dataset::new(vec![axis.clone(), axis], Block::real(re), Experiment::unknown())
    }

    #[test]
    fn weak_maxima_beside_a_line_do_not_move_it() {
        // a row of ripples on one side, each within reach of the one before
        let mut peaks = vec![(5.0, 5.0, 1000.0)];
        peaks.extend((1..9).map(|k| (5.0, 5.0 - 0.09 * f64::from(k), 160.0 - 10.0 * f64::from(k))));
        let found = pick(&matrix(&peaks, &[]), &CrossOptions { merge_hz: 30.0, ..CrossOptions::default() }).unwrap();
        let top = &found.peaks[0];
        assert!(top.lines.len() > 4, "the ripples belong to the group: {top:?}");
        assert!((top.at[1] - 5.0).abs() < 0.01, "{:?}", top.at);
    }

    #[test]
    fn off_the_crossings_only_what_stands_by_itself_is_clear() {
        // a known peak with a side lobe in its column, one of the same height far from it, and a streak
        let data = matrix(&[(5.0, 7.0, 1000.0), (5.2, 7.0, 120.0), (3.0, 7.0, 120.0)], &[2.0]);
        let line = |ppm| Known::line(ppm);
        let guide = Guide { f1: vec![line(5.0)], f2: vec![line(7.0), line(2.0)], one_bond: vec![] };
        let options = CrossOptions { resolution: Some([0.1, 0.03]), ..CrossOptions::default() };
        let found = guided(&data, &guide, &options).unwrap();
        let near = |list: &[CrossPeak], at: [f64; 2]| {
            list.iter().any(|p| (p.at[0] - at[0]).abs() < 0.05 && (p.at[1] - at[1]).abs() < 0.05)
        };
        assert!(near(&found.strongest_elsewhere, [5.2, 7.0]) && near(&found.strongest_elsewhere, [3.0, 7.0]));
        assert!(found.strongest_elsewhere.iter().any(|p| (p.at[1] - 2.0).abs() < 0.05), "the streak has maxima");
        assert_eq!(found.clear_elsewhere.len(), 1, "{:?}", found.clear_elsewhere);
        assert!(near(&found.clear_elsewhere, [3.0, 7.0]));
    }

    #[test]
    fn both_sides_of_the_diagonal() {
        // the last two lie closer than the lines are wide
        let shifts = [7.0, 5.0, 3.0, 1.0, 0.95];
        let protons: Vec<Known> = shifts.iter().map(|s| Known::line(*s)).collect();
        let mut peaks: Vec<(f64, f64, f64)> = shifts.iter().map(|s| (*s, *s, 500.0)).collect();
        // 7/5 on both sides; 7/3 only once although the other side is quiet; 5/1 only once with a streak on the other side
        peaks.extend([(7.0, 5.0, 100.0), (5.0, 7.0, 80.0), (7.0, 3.0, 100.0), (1.0, 5.0, 100.0)]);
        let data = matrix(&peaks, &[1.0]);
        let found = guided_pairs(&data, &protons, &CrossOptions::default()).unwrap();
        let sides = |pair: (usize, usize)| {
            let p = found.proposals.iter().find(|p| p.protons == pair);
            let p = p.unwrap_or_else(|| unreachable!("{pair:?} not in {found:?}"));
            p.sides.each_ref().map(|s| match s {
                Side::Seen { .. } => "seen",
                Side::Buried => "buried",
                Side::Missing => "missing",
            })
        };
        assert_eq!(sides((0, 1)), ["seen", "seen"]);
        assert_eq!(sides((0, 2)), ["seen", "missing"]);
        assert_eq!(sides((1, 3)), ["buried", "seen"]);
        assert_eq!(found.too_close, [(3, 4)]);
        assert!(!found.symmetrised);
    }

    #[test]
    fn the_mirror_image_decides_between_close_protons() {
        // in the indirect dimension the peak lies between 5.00 and 4.88, a little nearer to the wrong one
        let protons: Vec<Known> = [7.0, 5.0, 4.88].iter().map(|s| Known::line(*s)).collect();
        let data = matrix(&[(4.955, 7.0, 100.0), (7.0, 4.88, 100.0)], &[]);
        let options = CrossOptions { resolution: Some([0.15, 0.03]), ..CrossOptions::default() };
        let found = guided_pairs(&data, &protons, &options).unwrap();
        assert_eq!(found.proposals.len(), 1, "{found:?}");
        assert_eq!(found.proposals[0].protons, (0, 2));
        assert!(found.proposals[0].on_both_sides() && found.proposals[0].alternatives.is_empty());
        // the peak alone cannot tell
        let alone = guided_pairs(&matrix(&[(4.955, 7.0, 100.0)], &[]), &protons, &options).unwrap();
        assert_eq!((alone.proposals[0].protons, &alone.proposals[0].alternatives[..]), ((0, 1), &[(0, 2)][..]));
    }

    #[test]
    fn a_noisy_column_excuses_an_empty_side() {
        let protons = [Known::line(5.0), Known::line(1.0)];
        let mut data = matrix(&[(1.0, 5.0, 100.0)], &[]);
        let sides =
            |d: &Dataset| guided_pairs(d, &protons, &CrossOptions::default()).unwrap().proposals[0].sides.clone();
        assert!(matches!(sides(&data), [Side::Missing, Side::Seen { .. }]));
        // a streak through the empty place that happens to be calm just there
        let (row, column) = (data.axes[0].index(5.0) as usize, data.axes[1].index(1.0).round() as usize);
        for i in (0..SIZE).filter(|i| i.abs_diff(row) > 8) {
            data.block.re[i * SIZE + column] += if i % 2 == 0 { 30.0 } else { -30.0 };
        }
        assert!(matches!(sides(&data), [Side::Buried, Side::Seen { .. }]));
    }

    #[test]
    fn a_symmetrised_matrix_is_recognised() {
        let mut data = matrix(&[(7.0, 3.0, 100.0)], &[]);
        for i in 0..SIZE {
            for j in 0..i {
                let lower = data.block.re[i * SIZE + j].min(data.block.re[j * SIZE + i]);
                data.block.re[i * SIZE + j] = lower;
                data.block.re[j * SIZE + i] = lower;
            }
        }
        let protons = [Known::line(7.0), Known::line(3.0)];
        assert!(guided_pairs(&data, &protons, &CrossOptions::default()).unwrap().symmetrised);
        // a spectrum of two nuclei has no diagonal
        data.axes[0].nucleus = Some("13C".into());
        assert!(guided_pairs(&data, &protons, &CrossOptions::default()).is_err());
    }
}
