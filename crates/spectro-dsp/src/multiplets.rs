//! First-order analysis of multiplets.
//!
//! All first-order patterns up to four different couplings are tried. Their coupling constants come from the distances between the
//! lines, the best candidates are then fitted to the curve itself, with a common line shape and a linear slope of the heights for the
//! roof effect. A pattern is named only if it explains the curve and no other pattern does so equally well. Otherwise the answer is `m`,
//! with the reason and the candidates.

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
    /// Part of the curve that is not explained, 0 to 1 (root of the ratio of the squares).
    pub misfit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Multiplet {
    /// Centre of the pattern in ppm; for `m` the centre of the area.
    pub shift: f64,
    pub pattern: String,
    /// Coupling constants in Hz, largest first; empty for `s` and `m`.
    pub couplings: Vec<f64>,
    /// Positions of the separate lines in ppm, from high to low.
    pub lines: Vec<f64>,
    /// Width of a single line in Hz, if a pattern was fitted.
    pub width_hz: Option<f64>,
    pub misfit: Option<f64>,
    /// Why it is `m`, for people.
    pub reason: Option<String>,
    /// Other readings that were considered, best first.
    pub alternatives: Vec<Reading>,
}

/// Largest part of the curve that may stay unexplained.
const MISFIT: f64 = 0.10;
/// Two readings count as equally good if their misfits differ by less than this factor.
const EQUAL: f64 = 1.35;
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
        _ => "sept",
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
            Some((m, k)) if (*k - j).abs() <= same && *m + n <= 6 => {
                *k = (*k * f64::from(*m) + j * f64::from(n)) / f64::from(*m + n);
                *m += n;
            }
            _ => out.push((n, j)),
        }
    }
    out
}

/// Number of spins in each group for all patterns that are tried.
const PATTERNS: &[&[u8]] = &[
    &[1],
    &[2],
    &[3],
    &[4],
    &[5],
    &[6],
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

/// Analyses the signal between two positions.
pub fn analyse(data: &Dataset, from: f64, to: f64, options: &MultipletOptions) -> Result<Multiplet> {
    let axis = spectrum_axis(data)?;
    let (first, last) = index_range(axis, from, to)?;
    let noise = options.noise.unwrap_or_else(|| noise::series(&data.block.re));
    let hertz = hertz_per_point(axis);
    let cut: Vec<f64> = data.block.re[first..last].iter().map(|v| finite(*v) - noise.offset).collect();
    let sign =
        if cut.iter().copied().fold(0.0, f64::max) >= -cut.iter().copied().fold(0.0, f64::min) { 1.0 } else { -1.0 };
    let y: Vec<f64> = cut.iter().map(|v| v * sign).collect();
    let highest = y.iter().copied().fold(0.0, f64::max);
    let ppm = |hz: f64| axis.value(first as f64 + hz / hertz);
    let tops = maxima(&y, (6.0 * noise.sigma).max(0.02 * highest), (4.0 * noise.sigma).max(0.012 * highest));
    let area: f64 = y.iter().map(|v| v.max(0.0)).sum();
    let middle = y.iter().enumerate().map(|(i, v)| i as f64 * v.max(0.0)).sum::<f64>() / area.max(1e-300) * hertz;
    let unclear = |reason: String, alternatives: Vec<Reading>| Multiplet {
        shift: ppm(middle),
        pattern: "m".into(),
        couplings: vec![],
        lines: tops.iter().map(|t| ppm(t.index * hertz)).collect(),
        width_hz: None,
        misfit: None,
        reason: Some(reason),
        alternatives,
    };
    if tops.is_empty() || highest <= 0.0 {
        return Ok(unclear("no line stands out from the noise".into(), vec![]));
    }
    if tops.len() > MAX_LINES {
        return Ok(unclear(format!("{} lines, too many for a first-order pattern", tops.len()), vec![]));
    }
    let lines: Vec<(f64, f64)> = tops.iter().map(|t| (t.index * hertz, t.height)).collect();
    let mut widths: Vec<f64> = tops.iter().filter_map(|t| t.width).map(|w| w * hertz).collect();
    let width = if widths.is_empty() { 3.0 * hertz } else { median(&mut widths).max(1.5 * hertz) };
    let trace = trace(&y, hertz, &lines, width);

    // A weak line beside the multiplet would spoil the total width, so the search is repeated without the weakest ones.
    let mut tried: Vec<(Groups, f64)> = Vec::new();
    for share in [0.0, 0.05, 0.12] {
        let strong: Vec<(f64, f64)> = lines.iter().copied().filter(|l| l.1 >= share * highest).collect();
        if share > 0.0 && strong.len() == lines.len() {
            continue;
        }
        let Some((a, b)) = strong.first().zip(strong.last()) else { continue };
        let centre = (a.0 + b.0) / 2.0;
        for g in candidates(&strong, width) {
            let same = |t: &(Groups, f64)| {
                (t.1 - centre).abs() < 0.1 * width
                    && t.0.len() == g.len()
                    && t.0.iter().zip(&g).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.1 * width)
            };
            if !tried.iter().any(same) {
                tried.push((g, centre));
            }
        }
    }
    // a few steps tell which candidates are worth the full effort
    let start = |g: &Groups| -> Vec<f64> { [width, 0.0, 0.3].into_iter().chain(g.iter().map(|x| x.1)).collect() };
    let mut rough: Vec<Fit> =
        tried.iter().filter_map(|(g, centre)| fit(&trace, g, *centre, &start(g), width, 3)).collect();
    rough.sort_by(|a, b| a.misfit.total_cmp(&b.misfit));
    let mut kinds: Vec<Vec<u8>> = Vec::new();
    rough.retain(|f| {
        // sixteen in all, two of a kind
        let kind: Vec<u8> = f.groups.iter().map(|g| g.0).collect();
        let keep = kinds.len() < 16 && kinds.iter().filter(|k| **k == kind).count() < 2 || kind.is_empty();
        if keep {
            kinds.push(kind);
        }
        keep
    });
    let mut fits: Vec<(Groups, Fit)> = Vec::new();
    for f in rough {
        let Some(fit) = fit(&trace, &f.groups, f.centre, &f.parameters, width, 40) else { continue };
        if !fit.misfit.is_finite() {
            continue;
        }
        let groups = tidy(fit.groups.clone(), (0.12 * fit.width).max(0.15));
        // a coupling below the line width leaves no separate lines and is no measurement
        if groups.iter().any(|g| g.1 < 0.8 * fit.width) {
            continue;
        }
        let known = fits.iter_mut().find(|(g, _)| {
            g.len() == groups.len() && g.iter().zip(&groups).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.3)
        });
        match known {
            Some(k) if fit.misfit < k.1.misfit => *k = (groups, fit),
            Some(_) => {}
            None => fits.push((groups, fit)),
        }
    }
    let freedom = |g: &Groups| g.len();
    fits.sort_by(|a, b| a.1.misfit.total_cmp(&b.1.misfit));
    let reading = |(g, f): &(Groups, Fit)| Reading {
        pattern: name(g),
        couplings: g.iter().map(|x| x.1).collect(),
        misfit: f.misfit,
    };
    let Some(best) = fits.first() else {
        return Ok(unclear("no first-order pattern fits".into(), vec![]));
    };
    // the simplest pattern that is about as good as the best one; noise alone sets a lower bound to every misfit
    let floor = (noise.sigma * (trace.y.len() as f64).sqrt() / norm(&trace.y)).max(0.012);
    let bound = (EQUAL * best.1.misfit).max(2.0 * floor);
    let good = |f: &Fit| f.misfit <= if best.1.misfit <= MISFIT { bound.min(MISFIT) } else { bound };
    let least = fits.iter().filter(|(_, f)| good(f)).map(|(g, _)| freedom(g)).min().unwrap_or(0);
    let equal: Vec<&(Groups, Fit)> = fits.iter().filter(|(g, f)| good(f) && freedom(g) == least).collect();
    let Some(&chosen) = equal.first() else {
        return Ok(unclear("no first-order pattern fits".into(), vec![]));
    };
    let others = |skip: Option<&(Groups, Fit)>| -> Vec<Reading> {
        fits.iter().filter(|f| skip.is_none_or(|s| !std::ptr::eq(*f, s))).take(4).map(reading).collect()
    };
    if chosen.1.misfit > MISFIT {
        let percent = 100.0 * chosen.1.misfit;
        let reason = format!(
            "the best first-order pattern ({}) leaves {percent:.0} % of the curve unexplained",
            name(&chosen.0)
        );
        return Ok(unclear(reason, others(None)));
    }
    // patterns that differ in kind; the same kind with slightly other constants is the same answer
    if let Some(rival) = equal[1..].iter().find(|(g, f)| {
        f.misfit <= EQUAL * chosen.1.misfit.max(floor)
            && (g.iter().map(|x| x.0).ne(chosen.0.iter().map(|x| x.0))
                || g.iter().zip(&chosen.0).any(|(a, b)| (a.1 - b.1).abs() > 1.0))
    }) {
        let show = |g: &Groups| {
            let j: Vec<String> = g.iter().map(|x| format!("{:.1}", x.1)).collect();
            format!("{} ({} Hz)", name(g), j.join(", "))
        };
        let reason = format!("{} and {} fit equally well", show(&chosen.0), show(&rival.0));
        return Ok(unclear(reason, others(None)));
    }
    // a large line hides in the misfit what stands beside it
    let sticks = sticks(&chosen.0);
    let stray = lines.iter().find(|(x, h)| {
        let away = sticks.iter().map(|(p, _)| (chosen.1.centre + p - x).abs()).fold(f64::MAX, f64::min);
        *h > 0.04 * highest && away > 1.5 * chosen.1.width
    });
    if let Some((x, _)) = stray {
        let reason = format!("{} fits, but not the line at {:.3} ppm", name(&chosen.0), ppm(*x));
        return Ok(unclear(reason, others(None)));
    }
    let broad = chosen.0.is_empty() && options.usual_width.is_some_and(|u| chosen.1.width > 2.5 * u);
    Ok(Multiplet {
        shift: ppm(chosen.1.centre),
        pattern: if broad { "br s".into() } else { name(&chosen.0) },
        couplings: chosen.0.iter().map(|g| g.1).collect(),
        lines: tops.iter().map(|t| ppm(t.index * hertz)).collect(),
        width_hz: Some(chosen.1.width),
        misfit: Some(chosen.1.misfit),
        reason: None,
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

/// Sets of coupling constants worth a fit, best agreement with the positions and heights of the lines first.
fn candidates(lines: &[(f64, f64)], width: f64) -> Vec<Groups> {
    let mut out: Vec<Groups> = vec![vec![]];
    if lines.len() < 2 {
        // two lines closer than their width may look like one
        out.push(vec![(1, 0.6 * width)]);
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

    let mut scored: Vec<(f64, usize, Groups)> = Vec::new();
    let mut add = |pattern: usize, groups: Groups| {
        if groups.iter().all(|g| g.1 > 0.3 * width) {
            scored.push((mismatch(&sticks(&groups), lines, width), pattern, groups));
        }
    };
    for (k, spins) in PATTERNS.iter().enumerate() {
        match spins {
            [n] => {
                add(k, vec![(*n, span / f64::from(*n))]);
                if *n >= 5 {
                    // the outermost lines of a sextet or septet drown easily
                    add(k, vec![(*n, span / f64::from(*n - 2))]);
                }
            }
            _ => {
                // choose all but one from the distances; the last follows from the total width
                for free in 0..spins.len() {
                    if spins[..free].contains(&spins[free]) {
                        continue;
                    }
                    let others: Vec<u8> =
                        spins.iter().enumerate().filter(|(i, _)| *i != free).map(|(_, n)| *n).collect();
                    let mut chosen: Groups = Vec::new();
                    choose(&others, &constants, span, &mut chosen, &mut |chosen, rest| {
                        let mut groups = chosen.to_vec();
                        groups.push((spins[free], rest / f64::from(spins[free])));
                        add(k, groups);
                    });
                }
            }
        }
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the best few of each pattern, so that rivals are heard as well
    let mut taken = vec![0; PATTERNS.len()];
    for (_, pattern, groups) in scored {
        if taken[pattern] < 2 && out.len() < 24 {
            taken[pattern] += 1;
            out.push(groups);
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
fn mismatch(sticks: &[(f64, f64)], lines: &[(f64, f64)], width: f64) -> f64 {
    let centre = (lines[0].0 + lines[lines.len() - 1].0) / 2.0;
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
    misfit: f64,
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

/// Fits a pattern to the curve; height and a constant offset are always at their best values.
/// `start` holds width, slope, share of the Gaussian and coupling constants.
fn fit(trace: &Trace, groups: &Groups, centre: f64, start: &[f64], width: f64, steps: usize) -> Option<Fit> {
    let spins: Vec<u8> = groups.iter().map(|g| g.0).collect();
    let n = trace.x.len();
    if n < FIXED + spins.len() + 3 {
        return None;
    }
    let mut p = vec![centre];
    p.extend_from_slice(start);
    let size = norm(&trace.y);
    let mut curve = vec![0.0; n];
    let mut residual = |p: &[f64], out: &mut Vec<f64>| -> f64 {
        model(p, &spins, &trace.x, &mut curve);
        let linear = least_squares(
            n,
            2,
            |i, row| {
                row[0] = curve[i];
                row[1] = 1.0;
            },
            |i| (trace.y[i], 1.0),
        );
        out.clear();
        match linear {
            // a pattern does not stand on its head
            Some(l) if l[0] > 0.0 => out.extend(trace.y.iter().zip(&curve).map(|(y, c)| y - l[0] * c - l[1])),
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
    let groups = spins.iter().zip(&p[FIXED..]).map(|(n, j)| (*n, j.abs())).collect();
    Some(Fit { groups, parameters: p[1..].to_vec(), centre: p[0], width: p[1].abs(), misfit: cost / size.max(1e-300) })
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
            ("sept", &[(6, 6.8)]),
            ("dd", &[(1, 15.6), (1, 4.3)]),
            ("dd", &[(1, 8.0), (1, 6.0)]),
            ("dt", &[(1, 12.4), (2, 3.6)]),
            ("td", &[(2, 11.0), (1, 4.2)]),
            ("dq", &[(1, 15.5), (3, 6.7)]),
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

    #[test]
    fn what_is_not_first_order_stays_m() {
        // lines without any system
        let odd =
            [(4.10, 900.0, 1.0), (4.083, 300.0, 1.0), (4.05, 1000.0, 1.0), (4.041, 500.0, 1.0), (4.0, 700.0, 1.0)];
        let m = analyse(&lines("1H", 5.0, 6000, 2.0, &odd), 4.3, 3.7, &MultipletOptions::default()).unwrap();
        assert_eq!(m.pattern, "m", "{m:?}");
        assert!(m.reason.is_some() && m.couplings.is_empty() && m.lines.len() == 5);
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
