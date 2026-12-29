//! First-order analysis of multiplets.
//!
//! All first-order patterns up to four different couplings are tried. Their coupling constants come from the distances between the
//! lines, the best candidates are then fitted to the curve itself, with a common line shape and a linear slope of the heights for the
//! roof effect. A pattern is named only if it explains the curve, all its lines are where it puts them, inside the stretch and beside it,
//! and no other pattern does as well. Otherwise the answer is `m`, with the reason, the distance of the lines if it is the same
//! everywhere, and the candidates.

use crate::error::Result;
use crate::linalg::{least_squares, solve};
use crate::noise::{self, Noise};
use crate::peaks::{hertz_per_point, maxima, spectrum_axis};
use crate::slices::index_range;
use crate::stats::{finite, median};
use serde::{Deserialize, Serialize};
use spectro_io::Dataset;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MultipletOptions {
    /// Noise of the spectrum; measured if not given.
    pub noise: Option<Noise>,
    /// Usual width of single lines in this spectrum in Hz. With it a single line more than 2.5 times as wide is called `br s`.
    pub usual_width: Option<f64>,
}

/// One way to read a multiplet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// `s`, `d`, `dd`, `td`, ...; the letters follow the order of the couplings.
    pub pattern: String,
    /// Coupling constants in Hz, largest first.
    pub couplings: Vec<f64>,
    /// Part of the curve that is not explained, noise included, 0 to 1 (root of the ratio of the squares).
    pub misfit: f64,
}

/// Why a multiplet has no name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "doubt", rename_all = "snake_case")]
pub enum Doubt {
    /// No line stands out from the noise.
    Nothing,
    TooManyLines {
        count: usize,
    },
    /// The stretch ends in the middle of a line, at this end.
    Cut {
        at: f64,
    },
    /// Beside the stretch, at this position, stands a line that seems to belong to it.
    Continues {
        at: f64,
    },
    /// No first-order pattern puts lines where they are.
    NoPattern,
    /// The best pattern leaves too large a part of the curve unexplained; the part noise accounts for is not counted.
    Remainder {
        best: Reading,
        part: f64,
    },
    /// A pattern fits, but too many of its lines drown in the noise to be sure of it.
    Faint {
        best: Reading,
    },
    /// Two patterns fit equally well.
    Rivals {
        first: Reading,
        second: Reading,
    },
    /// A pattern fits, but a line at this position does not belong to it.
    Stray {
        best: Reading,
        at: f64,
    },
    /// More equal neighbours than there are names for.
    ManyNeighbours {
        count: usize,
    },
}

/// What has to be known about a pattern that has a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "remark", rename_all = "snake_case")]
pub enum Remark {
    /// Lines of the pattern outside the stretch, in ppm. They are there, but what was measured in the stretch lacks them.
    Outside { lines: Vec<f64> },
    /// So many of the outer lines are too weak to stand out from the noise; their number follows from the heights of the others.
    Unseen { count: usize, of: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Multiplet {
    /// Centre of the pattern in ppm; for `m` the centre of the area.
    pub shift: f64,
    pub pattern: String,
    /// Coupling constants in Hz, largest first; empty for `s` and `m`.
    pub couplings: Vec<f64>,
    /// Distance of neighbouring lines in Hz, for `m` with lines at equal distances.
    pub spacing: Option<f64>,
    /// Positions of the separate lines in ppm, from high to low.
    pub lines: Vec<f64>,
    /// Width of a single line in Hz, if a pattern was fitted.
    pub width_hz: Option<f64>,
    pub misfit: Option<f64>,
    /// Why it is `m`.
    pub doubt: Option<Doubt>,
    pub remarks: Vec<Remark>,
    /// Other readings that were considered, best first.
    pub alternatives: Vec<Reading>,
}

/// Largest part of the curve that may stay unexplained, not counting the noise.
const MISFIT: f64 = 0.10;
/// Two readings count as equally good if their misfits differ by less than this factor.
const EQUAL: f64 = 1.35;
/// Sum of squares in units of the noise by which one pattern may beat another by chance. 100 instead of the usual 10 to 30, because
/// neighbouring points of a zero-filled spectrum share their noise.
const CHANCE: f64 = 100.0;
/// Equal neighbours that still have a name of their own.
const NAMED: u8 = 9;
const MAX_LINES: usize = 40;
const MAX_POINTS: usize = 500;

/// Equivalent neighbours: number of spins and coupling constant in Hz.
type Group = (u8, f64);
type Groups = Vec<Group>;

fn letter(spins: u8) -> &'static str {
    match spins {
        1 => "d",
        2 => "t",
        3 => "q",
        4 => "quint",
        5 => "sext",
        6 => "sept",
        7 => "oct",
        8 => "nonet",
        9 => "decet",
        _ => "m",
    }
}

fn name(groups: &[Group]) -> String {
    let long = groups.iter().any(|g| g.0 > 3);
    let letters: Vec<&str> = groups.iter().map(|g| letter(g.0)).collect();
    if letters.is_empty() { "s".into() } else { letters.join(if long && letters.len() > 1 { " " } else { "" }) }
}

/// Distances from the centre in Hz and heights (sum 1).
fn sticks(groups: &[Group]) -> Vec<(f64, f64)> {
    let mut lines = vec![(0.0, 1.0)];
    for &(n, j) in groups {
        for _ in 0..n {
            let mut next: Vec<(f64, f64)> = Vec::with_capacity(2 * lines.len());
            for (p, h) in &lines {
                for d in [-0.5, 0.5] {
                    let q = p + d * j;
                    // equivalent neighbours give coinciding lines
                    match next.iter_mut().find(|l| (l.0 - q).abs() < 1e-6) {
                        Some(l) => l.1 += h / 2.0,
                        None => next.push((q, h / 2.0)),
                    }
                }
            }
            lines = next;
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
}

/// Neighbours with the same coupling constant within `same` Hz become one group; the largest coupling comes first.
fn tidy(mut groups: Groups, same: f64) -> Groups {
    groups.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out: Groups = Vec::new();
    for (n, j) in groups {
        match out.last_mut() {
            Some((m, k)) if (*k - j).abs() <= same && *m + n <= MOST_EQUAL => {
                *k = (*k * f64::from(*m) + j * f64::from(n)) / f64::from(*m + n);
                *m += n;
            }
            _ => out.push((n, j)),
        }
    }
    out
}

/// More equal neighbours than have a name are tried as well, so that they are not given the name of fewer.
const MOST_EQUAL: u8 = 12;

/// Number of spins in each group for all patterns that are tried.
const PATTERNS: &[&[u8]] = &[
    &[1],
    &[2],
    &[3],
    &[4],
    &[5],
    &[6],
    &[7],
    &[8],
    &[9],
    &[10],
    &[11],
    &[12],
    &[1, 1],
    &[1, 2],
    &[2, 2],
    &[1, 3],
    &[2, 3],
    &[1, 4],
    &[1, 6],
    &[2, 4],
    &[1, 1, 1],
    &[1, 1, 2],
    &[1, 2, 2],
    &[1, 1, 3],
    &[1, 1, 1, 1],
    &[1, 1, 1, 2],
];

/// The trace of the multiplet, prepared: positions in Hz from the first point (falling frequency), heights positive.
struct Trace {
    x: Vec<f64>,
    y: Vec<f64>,
}

/// The curve in the stretch and beside it: heights positive, positions in Hz from the first point of the stretch.
struct Around<'a> {
    values: &'a [f64],
    first: usize,
    /// Number of points in the stretch.
    count: usize,
    hertz: f64,
    offset: f64,
    /// What the whole stretch stands on.
    foot: Ground,
    sign: f64,
}

impl Around<'_> {
    fn end(&self) -> f64 {
        (self.count - 1) as f64 * self.hertz
    }

    /// Points from `low` to `high` Hz as far as the spectrum goes, and the position of the first one.
    fn between(&self, low: f64, high: f64) -> (f64, Vec<f64>) {
        let index = |x: f64| (x / self.hertz + self.first as f64).clamp(0.0, self.values.len() as f64);
        let (from, to) = (index(low).ceil() as usize, (index(high).floor() as usize + 1).min(self.values.len()));
        let part = self.values.get(from..to).unwrap_or_default();
        let start = (from as f64 - self.first as f64) * self.hertz;
        let foot = |i: usize| self.foot.at(start + i as f64 * self.hertz);
        let y = part.iter().enumerate().map(|(i, v)| (finite(*v) - self.offset) * self.sign - foot(i)).collect();
        (start, y)
    }

    fn highest(&self, x: f64, reach: f64) -> Option<f64> {
        self.between(x - reach, x + reach).1.into_iter().reduce(f64::max)
    }

    fn is_line(&self, x: f64, reach: f64, rise: f64) -> bool {
        let (start, y) = self.between(x - 4.0 * reach, x + 4.0 * reach);
        maxima(&y, rise, rise).iter().any(|t| (start + t.index * self.hertz - x).abs() <= reach)
    }

    /// An end of the stretch that lies on a line: within two line widths the curve comes down by more than `least`.
    fn cut(&self, width: f64, least: f64) -> Option<f64> {
        [0.0, self.end()].into_iter().find(|end| {
            let bare = |x: f64, reach: f64| self.between(x - reach, x + reach);
            let foot = |start: f64, i: usize| self.foot.at(start + i as f64 * self.hertz) - self.foot.at(*end);
            let (start, y) = bare(*end, 2.0 * width);
            let lowest = y.iter().enumerate().map(|(i, v)| v + foot(start, i)).fold(f64::MAX, f64::min);
            self.highest(*end, 0.6 * self.hertz).is_some_and(|v| v - lowest > least)
        })
    }
}

/// What the curve says about the lines a pattern predicts.
#[derive(Default)]
struct Sighting {
    /// Lines beside the stretch, in Hz.
    outside: Vec<f64>,
    /// Lines the noise would hide, and all lines.
    unseen: usize,
    lines: usize,
}

/// Looks for every line of a fitted pattern. None if one is not there, or beside the stretch has quite another height.
fn sighting(fit: &Fit, around: &Around, noise: f64, highest: f64) -> Option<Sighting> {
    let mut lines: Vec<(f64, f64)> = Vec::new();
    for (p, h) in sticks(&fit.groups) {
        match lines.last_mut() {
            Some(l) if p - l.0 < 0.7 * fit.width => {
                *l = ((l.0 * l.1 + p * h) / (l.1 + h), l.1 + h);
            }
            _ => lines.push((p, h)),
        }
    }
    let spins: Vec<u8> = fit.groups.iter().map(|g| g.0).collect();
    let positions: Vec<f64> = lines.iter().map(|l| fit.centre + l.0).collect();
    let mut expected = vec![0.0; lines.len()];
    let parameters: Vec<f64> = std::iter::once(fit.centre).chain(fit.parameters.iter().copied()).collect();
    model(&parameters, &spins, &positions, &mut expected);
    // lines that are not there can be made up for by a ground below zero
    let deepest = [fit.ground.from, fit.ground.to].map(|x| around.foot.at(x) + fit.ground.at(x));
    if deepest.iter().any(|g| *g < -(3.0 * noise).max(0.03 * highest)) {
        return None;
    }
    let least = (5.0 * noise).max(0.01 * highest);
    let mut sighting = Sighting { lines: lines.len(), ..Sighting::default() };
    for (x, e) in positions.iter().zip(expected.iter().map(|e| e * fit.height)) {
        let outside = *x < -0.3 * fit.width || *x > around.end() + 0.3 * fit.width;
        sighting.unseen += usize::from(e < 5.0 * noise);
        if e < least {
            continue;
        }
        let seen = around.highest(*x, 0.35 * fit.width)? - fit.ground.at(*x);
        // beside the stretch it has to be a line of its own, not the foot of another one
        if outside && !around.is_line(*x, 0.5 * fit.width, 0.3 * e) {
            return None;
        }
        if e - seen > least.max(0.5 * e) || (outside && seen - e > least.max(e)) {
            return None;
        }
        if outside {
            sighting.outside.push(*x);
        }
    }
    // lines at equal distances that go on beyond the pattern belong to more neighbours than it has
    let gaps: Vec<f64> = positions.windows(2).map(|w| w[1] - w[0]).collect();
    if let (Some(first), Some(last), [gap, others @ ..]) = (positions.first(), positions.last(), gaps.as_slice())
        && others.len() >= 3
        && others.iter().all(|g| (g - gap).abs() < 0.2 * fit.width)
        && [first - gap, last + gap].iter().any(|x| around.is_line(*x, 0.3 * fit.width, least))
    {
        return None;
    }
    Some(sighting)
}

/// Distance of the lines if it is the same everywhere.
fn spacing(lines: &[(f64, f64)], width: f64) -> Option<f64> {
    if lines.len() < 3 {
        return None;
    }
    let gaps: Vec<f64> = lines.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    gaps.iter().all(|g| (g - mean).abs() <= (0.2 * width).max(0.05 * mean)).then_some(mean)
}

/// A pattern with what the fit and the curve say about it.
struct Candidate {
    groups: Groups,
    fit: Fit,
    sighting: Sighting,
}

impl Candidate {
    fn reading(&self) -> Reading {
        Reading {
            pattern: name(&self.groups),
            couplings: self.groups.iter().map(|g| g.1).collect(),
            misfit: self.fit.misfit,
        }
    }

    fn is_alike(&self, other: &Self) -> bool {
        self.groups.len() == other.groups.len()
            && self.groups.iter().zip(&other.groups).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() <= 1.0)
    }
}

/// Patterns that fit and whose lines are all there, best first.
fn fitted(
    trace: &Trace,
    lines: &[(f64, f64)],
    width: f64,
    around: &Around,
    noise: f64,
    highest: f64,
) -> Vec<Candidate> {
    // A weak line beside the multiplet would spoil the total width, so the search is repeated without the weakest ones.
    let mut tried: Vec<(Groups, f64, f64)> = Vec::new();
    for share in [0.0, 0.05, 0.12] {
        let strong: Vec<(f64, f64)> = lines.iter().copied().filter(|l| l.1 >= share * highest).collect();
        if share > 0.0 && strong.len() == lines.len() {
            continue;
        }
        let Some((a, b)) = strong.first().zip(strong.last()) else { continue };
        let middle = (a.0 + b.0) / 2.0;
        // lines closer than their width look like one wide line with a dented top
        let nearest = strong.windows(2).map(|w| w[1].0 - w[0].0).fold(f64::MAX, f64::min);
        let narrow = (nearest < 0.7 * width).then_some(nearest);
        let usual = candidates(&strong, width).into_iter().map(|c| (c, width));
        let narrow = narrow.into_iter().flat_map(|w| candidates(&strong, w).into_iter().map(move |c| (c, w)));
        for ((g, shift), wide) in usual.chain(narrow) {
            let centre = middle + shift;
            let same = |t: &(Groups, f64, f64)| {
                t.2 == wide
                    && (t.1 - centre).abs() < 0.1 * width
                    && t.0.len() == g.len()
                    && t.0.iter().zip(&g).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.1 * width)
            };
            if !tried.iter().any(same) {
                tried.push((g, centre, wide));
            }
        }
    }
    // a few steps tell which candidates are worth the full effort
    let start = |g: &Groups, w: f64| -> Vec<f64> { [w, 0.0, 0.3].into_iter().chain(g.iter().map(|x| x.1)).collect() };
    let mut rough: Vec<Fit> =
        tried.iter().filter_map(|(g, centre, w)| fit(trace, g, *centre, &start(g, *w), width, 3)).collect();
    rough.sort_by(|a, b| a.misfit.total_cmp(&b.misfit));
    let mut kinds: Vec<Vec<u8>> = Vec::new();
    rough.retain(|f| {
        // twenty in all, two of a kind
        let kind: Vec<u8> = f.groups.iter().map(|g| g.0).collect();
        let keep = kinds.len() < 20 && kinds.iter().filter(|k| **k == kind).count() < 2 || kind.is_empty();
        if keep {
            kinds.push(kind);
        }
        keep
    });
    let mut fits: Vec<Candidate> = Vec::new();
    for f in rough {
        let Some(fit) = fit(trace, &f.groups, f.centre, &f.parameters, width, 40) else { continue };
        if !fit.misfit.is_finite() {
            continue;
        }
        let groups = tidy(fit.groups.clone(), (0.12 * fit.width).max(0.15));
        // two lines closer than 0.58 of their width have one top; a coupling that small is no measurement
        if groups.iter().any(|g| g.1 < 0.65 * fit.width) {
            continue;
        }
        let Some(sighting) = sighting(&fit, around, noise, highest) else { continue };
        let known = fits.iter_mut().find(|k| {
            k.groups.len() == groups.len()
                && k.groups.iter().zip(&groups).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.3)
        });
        let new = Candidate { groups, fit, sighting };
        match known {
            Some(k) if new.fit.misfit < k.fit.misfit => *k = new,
            Some(_) => {}
            None => fits.push(new),
        }
    }
    fits.sort_by(|a, b| a.fit.misfit.total_cmp(&b.fit.misfit));
    fits
}

/// Analyses the signal between two positions.
pub fn analyse(data: &Dataset, from: f64, to: f64, options: &MultipletOptions) -> Result<Multiplet> {
    let axis = spectrum_axis(data)?;
    let (first, last) = index_range(axis, from, to)?;
    let noise = options.noise.unwrap_or_else(|| noise::series(&data.block.re));
    let hertz = hertz_per_point(axis);
    let cut: Vec<f64> = data.block.re[first..last].iter().map(|v| finite(*v) - noise.offset).collect();
    let sign =
        if cut.iter().copied().fold(0.0, f64::max) >= -cut.iter().copied().fold(0.0, f64::min) { 1.0 } else { -1.0 };
    // on the foot of a solvent line the lines stand on something that is not theirs
    let foot = Ground::below(&cut.iter().map(|v| v * sign).collect::<Vec<_>>(), hertz, noise.sigma);
    let y: Vec<f64> = cut.iter().enumerate().map(|(i, v)| v * sign - foot.at(i as f64 * hertz)).collect();
    let highest = y.iter().copied().fold(0.0, f64::max);
    let ppm = |hz: f64| axis.value(first as f64 + hz / hertz);
    let tops = maxima(&y, (6.0 * noise.sigma).max(0.02 * highest), (4.0 * noise.sigma).max(0.012 * highest));
    let area: f64 = y.iter().map(|v| v.max(0.0)).sum();
    let middle = y.iter().enumerate().map(|(i, v)| i as f64 * v.max(0.0)).sum::<f64>() / area.max(1e-300) * hertz;
    let lines: Vec<(f64, f64)> = tops.iter().map(|t| (t.index * hertz, t.height)).collect();
    let mut widths: Vec<f64> = tops.iter().filter_map(|t| t.width).map(|w| w * hertz).collect();
    let width = if widths.is_empty() { 3.0 * hertz } else { median(&mut widths).max(1.5 * hertz) };
    let even = spacing(&lines, width);
    let unclear = |doubt: Doubt, alternatives: Vec<Reading>| Multiplet {
        shift: ppm(middle),
        pattern: "m".into(),
        couplings: vec![],
        spacing: match &doubt {
            // the lines may be too few to say it, the patterns that fit know it
            Doubt::Rivals { first: Reading { couplings: a, .. }, second: Reading { couplings: b, .. } } => {
                match (a.as_slice(), b.as_slice()) {
                    ([a], [b]) if (a - b).abs() < 0.3 => Some(*a),
                    _ => even,
                }
            }
            _ => even,
        },
        lines: lines.iter().map(|l| ppm(l.0)).collect(),
        width_hz: None,
        misfit: None,
        doubt: Some(doubt),
        remarks: vec![],
        alternatives,
    };
    if tops.is_empty() || highest <= 0.0 {
        return Ok(unclear(Doubt::Nothing, vec![]));
    }
    if tops.len() > MAX_LINES {
        return Ok(unclear(Doubt::TooManyLines { count: tops.len() }, vec![]));
    }
    let around = Around { values: &data.block.re, first, count: last - first, hertz, offset: noise.offset, foot, sign };
    if let Some(at) = around.cut(width, (6.0 * noise.sigma).max(0.15 * highest)) {
        return Ok(unclear(Doubt::Cut { at: ppm(at) }, vec![]));
    }
    let trace = trace(&y, hertz, &lines, width);
    let fits = fitted(&trace, &lines, width, &around, noise.sigma, highest);
    let Some(best) = fits.first() else {
        return Ok(unclear(Doubt::NoPattern, vec![]));
    };
    // What the noise leaves over is told from what the line shape leaves over. Only the latter makes small differences meaningless.
    let from_noise = (noise.sigma / norm(&trace.y)).powi(2);
    let unexplained = |c: &Candidate| (c.fit.misfit.powi(2) - from_noise * trace.y.len() as f64).max(0.0).sqrt();
    let as_good_as = |c: &Candidate| {
        let from_shape = unexplained(c).max(0.012).powi(2);
        (c.fit.misfit.powi(2) + (EQUAL * EQUAL - 1.0) * from_shape + CHANCE * from_noise).sqrt()
    };
    // the simplest pattern that is about as good as the best one, unless too much stays unexplained with it
    let bound = as_good_as(best);
    let good: Vec<&Candidate> = fits
        .iter()
        .filter(|c| c.fit.misfit <= bound && (unexplained(c) <= MISFIT || unexplained(best) > MISFIT))
        .collect();
    let least = good.iter().map(|c| c.groups.len()).min().unwrap_or(0);
    let Some(&chosen) = good.iter().find(|c| c.groups.len() == least) else {
        return Ok(unclear(Doubt::NoPattern, vec![]));
    };
    let others = |skip: Option<&Candidate>| -> Vec<Reading> {
        fits.iter().filter(|c| skip.is_none_or(|s| !std::ptr::eq(*c, s))).take(4).map(Candidate::reading).collect()
    };
    if unexplained(chosen) > MISFIT {
        return Ok(unclear(Doubt::Remainder { best: chosen.reading(), part: unexplained(chosen) }, others(None)));
    }
    // patterns that differ in kind; the same kind with slightly other constants is the same answer
    let rivals: Vec<&Candidate> = fits
        .iter()
        .filter(|c| c.groups.len() <= least && c.fit.misfit <= as_good_as(chosen) && !c.is_alike(chosen))
        .collect();
    if let Some(rival) = rivals.first() {
        // a line beside the stretch that would continue the lines in it
        let next = rivals.iter().chain([&chosen]).find_map(|c| c.sighting.outside.first());
        return Ok(match next {
            Some(at) => unclear(Doubt::Continues { at: ppm(*at) }, others(None)),
            None => unclear(Doubt::Rivals { first: chosen.reading(), second: rival.reading() }, others(None)),
        });
    }
    // Several couplings are read from many lines. If some of them drown, others may stand for quite another pattern.
    if chosen.sighting.unseen > 0 && (chosen.groups.len() > 2 || chosen.groups.len() == 2 && even.is_some()) {
        return Ok(unclear(Doubt::Faint { best: chosen.reading() }, others(None)));
    }
    // a large line hides in the misfit what stands beside it
    let sticks = sticks(&chosen.groups);
    let spins: Vec<u8> = chosen.fit.groups.iter().map(|g| g.0).collect();
    let parameters: Vec<f64> =
        std::iter::once(chosen.fit.centre).chain(chosen.fit.parameters.iter().copied()).collect();
    let mut explained = vec![0.0; lines.len()];
    model(&parameters, &spins, &lines.iter().map(|l| l.0).collect::<Vec<_>>(), &mut explained);
    let stray = lines.iter().zip(&explained).find(|((x, h), e)| {
        let away = sticks.iter().map(|(p, _)| (chosen.fit.centre + p - x).abs()).fold(f64::MAX, f64::min);
        h - *e * chosen.fit.height - chosen.fit.ground.at(*x) > 0.04 * highest && away > 1.5 * chosen.fit.width
    });
    if let Some(((x, _), _)) = stray {
        return Ok(unclear(Doubt::Stray { best: chosen.reading(), at: ppm(*x) }, others(None)));
    }
    if let Some((count, _)) = chosen.groups.iter().find(|g| g.0 > NAMED) {
        return Ok(unclear(Doubt::ManyNeighbours { count: usize::from(*count) }, others(None)));
    }
    let mut remarks = Vec::new();
    if !chosen.sighting.outside.is_empty() {
        remarks.push(Remark::Outside { lines: chosen.sighting.outside.iter().map(|x| ppm(*x)).collect() });
    }
    if chosen.sighting.unseen > 0 {
        remarks.push(Remark::Unseen { count: chosen.sighting.unseen, of: chosen.sighting.lines });
    }
    let broad = chosen.groups.is_empty() && options.usual_width.is_some_and(|u| chosen.fit.width > 2.5 * u);
    Ok(Multiplet {
        shift: ppm(chosen.fit.centre),
        pattern: if broad { "br s".into() } else { name(&chosen.groups) },
        couplings: chosen.groups.iter().map(|g| g.1).collect(),
        spacing: None,
        lines: lines.iter().map(|l| ppm(l.0)).collect(),
        width_hz: Some(chosen.fit.width),
        misfit: Some(chosen.fit.misfit),
        doubt: None,
        remarks,
        alternatives: others(Some(chosen)),
    })
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn trace(y: &[f64], hertz: f64, lines: &[(f64, f64)], width: f64) -> Trace {
    let low = lines.iter().map(|l| l.0).fold(f64::MAX, f64::min) - 5.0 * width;
    let high = lines.iter().map(|l| l.0).fold(f64::MIN, f64::max) + 5.0 * width;
    let from = (low / hertz).max(0.0) as usize;
    let to = ((high / hertz).max(0.0).ceil() as usize + 1).min(y.len());
    let every = (to - from).div_ceil(MAX_POINTS).max(1);
    let (x, y) = (from..to).step_by(every).map(|i| (i as f64 * hertz, y[i])).unzip();
    Trace { x, y }
}

/// Sets of coupling constants worth a fit, best agreement with the positions and heights of the lines first, each with the
/// distance of its centre from the middle of the lines.
fn candidates(lines: &[(f64, f64)], width: f64) -> Vec<(Groups, f64)> {
    let mut out: Vec<(Groups, f64)> = vec![(vec![], 0.0)];
    if lines.len() < 2 {
        // two lines closer than their width may look like one
        out.push((vec![(1, 0.6 * width)], 0.0));
        return out;
    }
    let (first, last) = (lines[0].0, lines[lines.len() - 1].0);
    let span = last - first;
    // every coupling constant is the distance of some line from the outermost one, seen from both ends
    let mut distances: Vec<f64> = lines[1..].iter().map(|l| l.0 - first).collect();
    distances.extend(lines[..lines.len() - 1].iter().map(|l| last - l.0));
    distances.sort_by(f64::total_cmp);
    let mut constants: Vec<f64> = Vec::new();
    let mut group: Vec<f64> = Vec::new();
    let near = 0.25 * width;
    for d in distances {
        if group.first().is_some_and(|g| d - g > near) {
            constants.push(group.iter().sum::<f64>() / group.len() as f64);
            group.clear();
        }
        group.push(d);
    }
    if !group.is_empty() {
        constants.push(group.iter().sum::<f64>() / group.len() as f64);
    }
    constants.truncate(24);

    let mut scored: Vec<(f64, usize, Groups, f64)> = Vec::new();
    let mut add = |pattern: usize, groups: Groups, shift: f64| {
        if groups.iter().any(|g| g.1 <= 0.3 * width) {
            return;
        }
        let score = mismatch(&sticks(&groups), shift, lines, width);
        // many equal neighbours give lines at equal distances or none at all, so a poor agreement is not worth a fit
        if score < 0.7 || !matches!(groups.as_slice(), [(4.., _)]) {
            scored.push((score, pattern, groups, shift));
        }
    };
    for (k, spins) in PATTERNS.iter().enumerate() {
        match spins {
            [n] => {
                // the outer lines of many neighbours drown easily: 1 : 8 : 28 : 56 : 70 for eight of them
                for missing in 0..=(n - 1).min(n / 2 + 1) {
                    let j = span / f64::from(n - missing);
                    let shifts: &[f64] = if missing % 2 == 0 { &[0.0] } else { &[-0.5, 0.5] };
                    for shift in shifts {
                        add(k, vec![(*n, j)], shift * j);
                    }
                }
            }
            _ => {
                if *spins == [1, 1] && lines.len() == 3 {
                    // two couplings that differ by less than the width of a line: a triplet with a blunt line in the middle
                    add(k, vec![(1, span / 2.0 + 0.25 * width), (1, span / 2.0 - 0.25 * width)], 0.0);
                }
                // choose all but one from the distances; the last follows from the total width
                for free in 0..spins.len() {
                    if spins[..free].contains(&spins[free]) {
                        continue;
                    }
                    let others: Vec<u8> =
                        spins.iter().enumerate().filter(|(i, _)| *i != free).map(|(_, n)| *n).collect();
                    let mut chosen: Groups = Vec::new();
                    choose(&others, &constants, span, &mut chosen, &mut |chosen, rest| {
                        let n = spins[free];
                        // of a narrow quartet in a wide doublet often only the two inner lines are seen
                        for seen in [n].into_iter().chain((n >= 3).then(|| n - 2)) {
                            let mut groups = chosen.to_vec();
                            groups.push((n, rest / f64::from(seen)));
                            add(k, groups, 0.0);
                        }
                    });
                }
            }
        }
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the best few of each pattern, so that rivals are heard as well
    let mut taken = vec![0; PATTERNS.len()];
    for (_, pattern, groups, shift) in scored {
        if taken[pattern] < 2 && out.len() < 32 {
            taken[pattern] += 1;
            out.push((groups, shift));
        }
    }
    out
}

fn choose(spins: &[u8], constants: &[f64], rest: f64, chosen: &mut Groups, done: &mut dyn FnMut(&[Group], f64)) {
    let Some((n, others)) = spins.split_first() else {
        done(chosen, rest);
        return;
    };
    for j in constants {
        // equal numbers of spins in falling order only, to see each set once
        if chosen.last().is_some_and(|c| c.0 == *n && *j > c.1) {
            break;
        }
        let left = rest - f64::from(*n) * j;
        if left <= 0.0 {
            break;
        }
        chosen.push((*n, *j));
        choose(others, constants, left, chosen, done);
        chosen.pop();
    }
}

/// Disagreement between a pattern and the lines read from the curve. 0 is perfect.
fn mismatch(sticks: &[(f64, f64)], shift: f64, lines: &[(f64, f64)], width: f64) -> f64 {
    let centre = (lines[0].0 + lines[lines.len() - 1].0) / 2.0 + shift;
    // lines closer than their width appear as one
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for &(p, h) in sticks {
        match merged.last_mut() {
            Some(l) if p - l.0 < 0.7 * width => {
                l.0 = (l.0 * l.1 + p * h) / (l.1 + h);
                l.1 += h;
            }
            _ => merged.push((p, h)),
        }
    }
    let total: f64 = lines.iter().map(|l| l.1).sum();
    let allowed = 0.5 * width;
    let mut cost = 0.0;
    let mut used = vec![0.0; merged.len()];
    for (x, h) in lines {
        let near =
            merged.iter().enumerate().map(|(k, m)| (k, (m.0 + centre - x).abs())).min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((k, d)) if d <= allowed => {
                used[k] += h / total;
                cost += h / total * (d / allowed).powi(2) * 0.3;
            }
            _ => cost += h / total + 0.05,
        }
    }
    cost + merged.iter().zip(&used).map(|(m, u)| (m.1 - u).abs()).sum::<f64>()
}

struct Fit {
    groups: Groups,
    /// As `start` of [`fit`].
    parameters: Vec<f64>,
    centre: f64,
    width: f64,
    /// Height of all lines together.
    height: f64,
    /// What they stand on.
    ground: Ground,
    misfit: f64,
}

/// A straight line below the lines: height in the middle and difference between the ends of the fitted part.
struct Ground {
    level: f64,
    slope: f64,
    from: f64,
    to: f64,
}

impl Ground {
    /// The highest straight line in the middle of the stretch that stays below the curve everywhere: an edge of the lower convex
    /// hull. Zero where the curve comes down to the noise.
    fn below(y: &[f64], hertz: f64, noise: f64) -> Self {
        // the lowest of some hundred points lies about so far below their middle
        let point = |i: usize| (i as f64 * hertz, (y[i] + 2.5 * noise).max(0.0));
        let mut hull: Vec<(f64, f64)> = Vec::new();
        for c in (0..y.len()).map(point) {
            while let [.., a, b] = hull.as_slice() {
                if (b.1 - a.1) * (c.0 - a.0) < (c.1 - a.1) * (b.0 - a.0) {
                    break;
                }
                hull.pop();
            }
            hull.push(c);
        }
        let middle = (y.len().max(1) - 1) as f64 * hertz / 2.0;
        match hull.windows(2).find(|w| w[1].0 >= middle) {
            Some([a, b]) => Self { level: (a.1 + b.1) / 2.0, slope: b.1 - a.1, from: a.0, to: b.0 },
            _ => Self { level: 0.0, slope: 0.0, from: 0.0, to: hertz },
        }
    }

    fn at(&self, x: f64) -> f64 {
        self.level + self.slope * ((x - self.from) / (self.to - self.from) - 0.5)
    }
}

/// Parameters: centre, width, slope of the heights, share of the Gaussian shape, coupling constants.
const FIXED: usize = 4;

fn model(p: &[f64], spins: &[u8], x: &[f64], out: &mut [f64]) {
    let groups: Groups = spins.iter().zip(&p[FIXED..]).map(|(n, j)| (*n, j.abs())).collect();
    let lines = sticks(&groups);
    let span = lines.iter().map(|l| l.0.abs()).fold(1e-9, f64::max);
    let (centre, half, slope, gauss) = (p[0], p[1].abs().max(1e-6) / 2.0, p[2].clamp(-0.8, 0.8), p[3].clamp(0.0, 1.0));
    for (o, x) in out.iter_mut().zip(x) {
        *o = lines
            .iter()
            .map(|(q, h)| {
                let d = ((x - centre - q) / half).powi(2);
                let bell = if gauss > 0.0 && d < 60.0 { gauss * (-std::f64::consts::LN_2 * d).exp() } else { 0.0 };
                h * (1.0 + slope * q / span) * ((1.0 - gauss) / (1.0 + d) + bell)
            })
            .sum();
    }
}

/// Fits a pattern to the curve; its height and the straight line below it are always at their best values.
/// `start` holds width, slope, share of the Gaussian and coupling constants.
fn fit(trace: &Trace, groups: &Groups, centre: f64, start: &[f64], width: f64, steps: usize) -> Option<Fit> {
    let spins: Vec<u8> = groups.iter().map(|g| g.0).collect();
    let n = trace.x.len();
    if n < FIXED + spins.len() + 4 {
        return None;
    }
    let mut p = vec![centre];
    p.extend_from_slice(start);
    let mut curve = vec![0.0; n];
    let scale = std::cell::Cell::new([0.0; 3]);
    let along = |i: usize| (trace.x[i] - trace.x[0]) / (trace.x[n - 1] - trace.x[0]) - 0.5;
    let mut residual = |p: &[f64], out: &mut Vec<f64>| -> f64 {
        model(p, &spins, &trace.x, &mut curve);
        let linear = least_squares(
            n,
            3,
            |i, row| {
                row[0] = curve[i];
                row[1] = 1.0;
                row[2] = along(i);
            },
            |i| (trace.y[i], 1.0),
        );
        out.clear();
        scale.set(linear.as_ref().map_or([0.0; 3], |l| [l[0], l[1], l[2]]));
        match linear {
            // a pattern does not stand on its head
            Some(l) if l[0] > 0.0 => {
                out.extend((0..n).map(|i| trace.y[i] - l[0] * curve[i] - l[1] - l[2] * along(i)));
            }
            _ => out.extend_from_slice(&trace.y),
        }
        norm(out)
    };
    let mut r = Vec::with_capacity(n);
    let mut cost = residual(&p, &mut r);
    let unknowns = p.len();
    let mut damping = 1e-2;
    let mut shifted = Vec::with_capacity(n);
    for _ in 0..steps {
        // derivatives by small changes
        let mut jacobian = vec![0.0; unknowns * n];
        for k in 0..unknowns {
            let h = match k {
                2 | 3 => 1e-3,
                _ => 1e-3 * width,
            };
            let mut q = p.clone();
            // the share of the Gaussian ends at 1
            let h = if k == 3 && q[3] + h > 1.0 { -h } else { h };
            q[k] += h;
            residual(&q, &mut shifted);
            for i in 0..n {
                jacobian[k * n + i] = (shifted[i] - r[i]) / h;
            }
        }
        let dot = |a: usize, b: usize| (0..n).map(|i| jacobian[a * n + i] * jacobian[b * n + i]).sum::<f64>();
        let mut a = vec![0.0; unknowns * unknowns];
        for i in 0..unknowns {
            for j in i..unknowns {
                a[i * unknowns + j] = dot(i, j);
                a[j * unknowns + i] = a[i * unknowns + j];
            }
        }
        let gradient: Vec<f64> =
            (0..unknowns).map(|k| -(0..n).map(|i| jacobian[k * n + i] * r[i]).sum::<f64>()).collect();
        let mut improved = false;
        for _ in 0..6 {
            let mut m = a.clone();
            for k in 0..unknowns {
                m[k * unknowns + k] = m[k * unknowns + k] * (1.0 + damping) + 1e-12;
            }
            let mut step = gradient.clone();
            if !solve(&mut m, &mut step) {
                damping *= 10.0;
                continue;
            }
            let mut q: Vec<f64> = p.iter().zip(&step).map(|(p, s)| p + s).collect();
            q[1] = q[1].clamp(0.3 * width, 3.0 * width);
            q[2] = q[2].clamp(-0.8, 0.8);
            q[3] = q[3].clamp(0.0, 1.0);
            let new = residual(&q, &mut shifted);
            if new < cost {
                improved = cost - new > 1e-5 * cost;
                cost = new;
                p = q;
                std::mem::swap(&mut r, &mut shifted);
                damping = (damping / 5.0).max(1e-9);
                break;
            }
            damping *= 6.0;
        }
        if !improved {
            break;
        }
    }
    residual(&p, &mut r);
    let groups = spins.iter().zip(&p[FIXED..]).map(|(n, j)| (*n, j.abs())).collect();
    let [height, level, slope] = scale.get();
    let ground = Ground { level, slope, from: trace.x[0], to: trace.x[n - 1] };
    // compared with the lines alone: what they stand on would make every pattern look good
    let size = trace.x.iter().zip(&trace.y).map(|(x, y)| (y - ground.at(*x)).powi(2)).sum::<f64>().sqrt();
    let (width, misfit) = (p[1].abs(), cost / size.max(1e-300));
    Some(Fit { groups, parameters: p[1..].to_vec(), centre: p[0], width, height, ground, misfit })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::peaks::tests::lines;

    /// Curve of a pattern at 4 ppm (300 MHz), heights with a slope for the roof effect.
    fn simulated(groups: &[Group], width: f64, slope: f64, noise: f64) -> Dataset {
        let sticks = sticks(groups);
        let span = sticks.iter().map(|l| l.0.abs()).fold(1e-9, f64::max);
        let l: Vec<(f64, f64, f64)> =
            sticks.iter().map(|(p, h)| (4.0 - p / 300.0, 10000.0 * h * (1.0 + slope * p / span), width)).collect();
        lines("1H", 5.0, 6000, noise, &l)
    }

    fn read(groups: &[Group], width: f64, slope: f64) -> Multiplet {
        analyse(&simulated(groups, width, slope, 5.0), 4.3, 3.7, &MultipletOptions::default()).unwrap()
    }

    #[test]
    fn patterns_and_constants_are_found() {
        let cases: &[(&str, &[(u8, f64)])] = &[
            ("s", &[]),
            ("d", &[(1, 7.2)]),
            ("t", &[(2, 6.8)]),
            ("q", &[(3, 7.1)]),
            ("quint", &[(4, 6.5)]),
            ("sext", &[(5, 7.1)]),
            ("sept", &[(6, 6.8)]),
            ("oct", &[(7, 6.9)]),
            ("nonet", &[(8, 6.8)]),
            ("decet", &[(9, 6.7)]),
            ("dd", &[(1, 15.6), (1, 4.3)]),
            ("dd", &[(1, 10.0), (1, 9.1)]),
            ("dd", &[(1, 8.0), (1, 6.0)]),
            ("dt", &[(1, 12.4), (2, 3.6)]),
            ("td", &[(2, 11.0), (1, 4.2)]),
            ("dq", &[(1, 15.5), (3, 6.7)]),
            ("sept d", &[(6, 7.0), (1, 2.8)]),
            ("qd", &[(3, 7.0), (1, 1.9)]),
            ("tt", &[(2, 12.0), (2, 3.9)]),
            ("ddd", &[(1, 17.2), (1, 10.4), (1, 7.6)]),
            ("ddd", &[(1, 13.0), (1, 9.1), (1, 2.6)]),
            ("ddt", &[(1, 17.0), (1, 10.2), (2, 6.6)]),
        ];
        for (expected, groups) in cases {
            for slope in [0.0, 0.12] {
                let m = read(groups, 1.0, slope);
                assert_eq!(&m.pattern, expected, "{groups:?} slope {slope}: {m:?}");
                for (j, g) in m.couplings.iter().zip(*groups) {
                    assert!((j - g.1).abs() < 0.3, "{groups:?}: {m:?}");
                }
                assert!((m.shift - 4.0).abs() < 0.3 / 300.0);
            }
        }
    }

    /// The same in noise; `turn` moves the noise along the axis, so that the same pattern is seen in another piece of it.
    fn noisy(groups: &[Group], noise: f64, turn: usize) -> Dataset {
        let mut data = simulated(groups, 1.6, 0.0, 0.0);
        let mut only = lines("1H", 5.0, 6000, noise, &[]).block.re;
        only.rotate_left(turn);
        data.block.re.iter_mut().zip(&only).for_each(|(v, n)| *v += n);
        data
    }

    /// 1 : 8 : 28 : 56 : 70 : 56 : 28 : 8 : 1 without its weakest lines looks like 1 : 6 : 15 : 20 : 15 : 6 : 1.
    #[test]
    fn a_pattern_gets_its_own_name_or_none() {
        let mut cases: Vec<Groups> = (1..=NAMED).map(|n| vec![(n, 6.8)]).collect();
        cases.extend([vec![], vec![(1, 12.0), (1, 5.0)], vec![(1, 15.5), (3, 6.7)], vec![(2, 11.0), (1, 4.2)]]);
        for groups in cases {
            let highest = 10000.0 * sticks(&groups).iter().map(|l| l.1).fold(0.0, f64::max);
            for snr in [10.0, 20.0, 50.0, 120.0, 1000.0] {
                for turn in [0, 700, 1900] {
                    let data = noisy(&groups, highest / snr, turn);
                    let m = analyse(&data, 4.3, 3.7, &MultipletOptions::default()).unwrap();
                    let right = m.pattern == name(&groups)
                        && m.couplings.iter().zip(&groups).all(|(j, g)| (j - g.1).abs() < 3.0 / snr.sqrt());
                    let unsure = m.pattern == "m" && m.doubt.is_some();
                    let what = format!("{} at S/N {snr}, noise from {turn}", name(&groups));
                    assert!(right || unsure, "{what}: {m:?}");
                    // with nearly all lines well above the noise there is no excuse
                    assert!(right || snr < 100.0, "{what}: {m:?}");
                    let hidden = sticks(&groups).iter().filter(|l| 10000.0 * l.1 < 3.0 * highest / snr).count();
                    let said = m.remarks.iter().any(|r| matches!(r, Remark::Unseen { .. }));
                    assert!(unsure || said || hidden == 0, "{what}: {hidden} lines are hidden: {m:?}");
                    if let (true, [(4.., _)]) = (unsure, groups.as_slice()) {
                        assert!(m.spacing.is_none_or(|d| (d - 6.8).abs() < 0.4), "{what}: {m:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn more_neighbours_than_names_are_told_by_the_distance_of_the_lines() {
        for n in [10, 11, 12, 14] {
            let m = read(&[(n, 6.8)], 1.6, 0.0);
            assert_eq!(m.pattern, "m", "{n}: {m:?}");
            assert!(m.spacing.is_some_and(|d| (d - 6.8).abs() < 0.2), "{n}: {m:?}");
        }
    }

    #[test]
    fn a_stretch_that_cuts_a_multiplet_is_noticed() {
        // a triplet of 9.5 Hz at 4 ppm and 300 MHz: lines at 4.0317, 4 and 3.9683
        let triplet = simulated(&[(2, 9.5)], 1.6, 0.0, 5.0);
        let read = |from: f64, to: f64| analyse(&triplet, from, to, &MultipletOptions::default()).unwrap();
        assert_eq!(read(4.06, 3.94).pattern, "t");
        for (from, to) in [(4.06, 3.9683), (4.06, 3.967), (4.0317, 3.94), (4.06, 3.97)] {
            let m = read(from, to);
            assert!(matches!(m.doubt, Some(Doubt::Cut { .. })), "{from} to {to}: {m:?}");
        }
        for (from, to) in [(4.06, 3.985), (4.015, 3.94)] {
            let m = read(from, to);
            assert!(matches!(m.doubt, Some(Doubt::Continues { .. })), "{from} to {to}: {m:?}");
        }
        // the outer lines of a nonet are easily left out
        let nonet = simulated(&[(8, 6.8)], 1.6, 0.0, 1.0);
        let m = analyse(&nonet, 4.08, 3.92, &MultipletOptions::default()).unwrap();
        assert_eq!(m.pattern, "nonet", "{m:?}");
        assert!(matches!(&m.remarks[..], [Remark::Outside { lines }] if lines.len() == 2), "{m:?}");
    }

    #[test]
    fn a_neighbour_does_not_make_a_doublet_doubtful() {
        // the outer lines of a quartet would lie beside the stretch, where there is nothing, or something else
        for beside in [None, Some(4.06), Some(4.0381)] {
            let mut l = vec![(4.0127, 1000.0, 1.0), (4.0, 1000.0, 1.0)];
            l.extend(beside.map(|at| (at, 3000.0, 1.0)));
            let data = lines("1H", 5.0, 6000, 2.0, &l);
            let m = analyse(&data, 4.02, 3.992, &MultipletOptions::default()).unwrap();
            assert_eq!(m.pattern, "d", "{beside:?}: {m:?}");
        }
    }

    #[test]
    fn a_multiplet_on_the_foot_of_the_solvent_is_read() {
        // water at 4.7 ppm, a thousand times as high and 6 Hz wide
        for (expected, groups) in [("d", &[(1, 3.8)][..]), ("t", &[(2, 8.5)]), ("dd", &[(1, 10.0), (1, 3.8)])] {
            let mut data = simulated(groups, 1.2, 0.0, 5.0);
            let water = lines("1H", 5.0, 6000, 0.0, &[(4.7, 5e6, 6.0)]);
            data.block.re.iter_mut().zip(&water.block.re).for_each(|(v, w)| *v += w);
            let m = analyse(&data, 4.05, 3.95, &MultipletOptions::default()).unwrap();
            assert_eq!(m.pattern, expected, "{m:?}");
            assert!(m.couplings.iter().zip(groups).all(|(j, g)| (j - g.1).abs() < 0.2), "{m:?}");
        }
    }

    #[test]
    fn what_is_not_first_order_stays_m() {
        // lines without any system
        let odd =
            [(4.10, 900.0, 1.0), (4.083, 300.0, 1.0), (4.05, 1000.0, 1.0), (4.041, 500.0, 1.0), (4.0, 700.0, 1.0)];
        let m = analyse(&lines("1H", 5.0, 6000, 2.0, &odd), 4.3, 3.7, &MultipletOptions::default()).unwrap();
        assert_eq!(m.pattern, "m", "{m:?}");
        assert!(m.doubt.is_some() && m.couplings.is_empty() && m.spacing.is_none() && m.lines.len() == 5);
        // nothing but noise
        let m = analyse(&lines("1H", 5.0, 6000, 2.0, &[]), 4.3, 3.7, &MultipletOptions::default()).unwrap();
        assert_eq!(m.pattern, "m");
    }

    #[test]
    fn a_broad_line_is_called_broad() {
        let data = lines("1H", 5.0, 6000, 2.0, &[(4.0, 1000.0, 12.0)]);
        let usual = MultipletOptions { usual_width: Some(1.0), ..MultipletOptions::default() };
        assert_eq!(analyse(&data, 4.3, 3.7, &usual).unwrap().pattern, "br s");
        assert_eq!(analyse(&data, 4.3, 3.7, &MultipletOptions::default()).unwrap().pattern, "s");
    }
}
