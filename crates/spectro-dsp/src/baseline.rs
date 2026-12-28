//! Finding and removing an uneven baseline.
//!
//! Two ways: a polynomial through the regions without signal, and a smooth curve from asymmetrically reweighted penalised
//! least squares (arPLS, Baek et al., Analyst 2015, 140, 250), which needs no regions and follows humps.

use crate::linalg::{least_squares, smooth};
use crate::noise;
use crate::recipe::Baseline;
use crate::stats::{centre_and_spread, finite, median};
use std::collections::VecDeque;

/// Number of points a spectrum is condensed to before the smooth curve is fitted; `stiffness` refers to it.
pub const SMOOTH_POINTS: usize = 2048;

/// Highest order of a polynomial baseline that is still sensible.
pub const MAX_ORDER: u8 = 15;

/// Baseline of a series of values, or none if it cannot be determined (then nothing should be subtracted).
pub fn estimate(values: &[f64], method: Baseline) -> Option<Vec<f64>> {
    match method {
        Baseline::None => None,
        Baseline::Polynomial { order } => polynomial(values, order.min(MAX_ORDER)),
        Baseline::Smooth { stiffness } => penalised(values, stiffness),
    }
}

/// Subtracts the baseline in place; false if none could be determined.
pub fn subtract(values: &mut [f64], method: Baseline) -> bool {
    let Some(line) = estimate(values, method) else { return false };
    values.iter_mut().zip(line).for_each(|(v, b)| *v -= b);
    true
}

/// Marks the points that belong to no signal.
///
/// A point is free of signal if, in the window around it, the difference between the highest and the lowest value is what
/// noise alone would give (Golotvin and Williams, J. Magn. Reson. 2000, 146, 122). A slow roll of the baseline changes little
/// within a window, so it is not mistaken for signal.
pub fn signal_free(values: &[f64]) -> Vec<bool> {
    let n = values.len();
    let window = (n / 512).clamp(8, 128).min(n);
    if window < 4 {
        return vec![true; n];
    }
    let range = moving_range(values, window);
    // The range of pure noise is best learned from the data: neighbouring points are correlated by zero filling and
    // weighting, so tables for independent points would be wrong.
    let sigma = noise::series(values).sigma;
    let mut quiet: Vec<f64> = range.iter().step_by(window / 2).copied().filter(|r| *r > 0.0).collect();
    if quiet.is_empty() || sigma <= 0.0 {
        return vec![true; n];
    }
    quiet.sort_by(f64::total_cmp);
    let typical = quiet[quiet.len() / 5];
    let limit = (1.6 * typical).clamp(2.5 * sigma, 8.0 * sigma);
    range.iter().map(|r| *r <= limit).collect()
}

/// Highest minus lowest value in a window centred at each point.
fn moving_range(values: &[f64], window: usize) -> Vec<f64> {
    let n = values.len();
    let half = window / 2;
    let v = |i: usize| finite(values[i]);
    let (mut high, mut low): (VecDeque<usize>, VecDeque<usize>) = (VecDeque::new(), VecDeque::new());
    let mut out = Vec::with_capacity(n);
    let mut next = 0;
    for i in 0..n {
        let (from, to) = (i.saturating_sub(half), (i + half).min(n - 1));
        while next <= to {
            while high.back().is_some_and(|&k| v(k) <= v(next)) {
                high.pop_back();
            }
            while low.back().is_some_and(|&k| v(k) >= v(next)) {
                low.pop_back();
            }
            high.push_back(next);
            low.push_back(next);
            next += 1;
        }
        while high.front().is_some_and(|&k| k < from) {
            high.pop_front();
        }
        while low.front().is_some_and(|&k| k < from) {
            low.pop_front();
        }
        out.push(match (high.front(), low.front()) {
            (Some(&h), Some(&l)) => v(h) - v(l),
            _ => 0.0,
        });
    }
    out
}

fn chebyshev(x: f64, out: &mut [f64]) {
    for k in 0..out.len() {
        out[k] = match k {
            0 => 1.0,
            1 => x,
            _ => 2.0 * x * out[k - 1] - out[k - 2],
        };
    }
}

fn polynomial(values: &[f64], order: u8) -> Option<Vec<f64>> {
    let n = values.len();
    let unknowns = usize::from(order) + 1;
    if n < 4 * unknowns {
        return None;
    }
    let free = signal_free(values);
    // condensed: mean of the signal-free points of each small group
    let group = n.div_ceil(4096);
    let mut nodes: Vec<(f64, f64, f64)> = Vec::with_capacity(n.div_ceil(group));
    for start in (0..n).step_by(group) {
        let (mut x, mut y, mut w) = (0.0, 0.0, 0.0);
        for i in start..(start + group).min(n) {
            if free[i] {
                x += i as f64;
                y += finite(values[i]);
                w += 1.0;
            }
        }
        if w > 0.0 {
            nodes.push((2.0 * x / w / (n - 1) as f64 - 1.0, y / w, w));
        }
    }
    let mut scratch = Vec::new();
    let mut coefficients = None;
    for _ in 0..8 {
        if nodes.len() < 3 * unknowns {
            break;
        }
        let fit =
            least_squares(nodes.len(), unknowns, |i, row| chebyshev(nodes[i].0, row), |i| (nodes[i].1, nodes[i].2))?;
        let mut row = vec![0.0; unknowns];
        let mut value = |x: f64| {
            chebyshev(x, &mut row);
            row.iter().zip(&fit).map(|(a, b)| a * b).sum::<f64>()
        };
        let residuals: Vec<f64> = nodes.iter().map(|(x, y, _)| y - value(*x)).collect();
        let (_, spread) = centre_and_spread(residuals.iter().copied(), &mut scratch);
        coefficients = Some(fit);
        let before = nodes.len();
        let mut kept = residuals.iter().map(|r| r.abs() <= 3.0 * spread);
        nodes.retain(|_| kept.next().unwrap_or(false));
        if nodes.len() == before || spread == 0.0 {
            break;
        }
    }
    let coefficients = coefficients?;
    let mut row = vec![0.0; unknowns];
    let line = (0..n)
        .map(|i| {
            chebyshev(2.0 * i as f64 / (n - 1) as f64 - 1.0, &mut row);
            row.iter().zip(&coefficients).map(|(a, b)| a * b).sum()
        })
        .collect();
    Some(line)
}

fn penalised(values: &[f64], stiffness: f64) -> Option<Vec<f64>> {
    let n = values.len();
    if n < 16 || !stiffness.is_finite() || stiffness <= 0.0 {
        return None;
    }
    let group = n.div_ceil(SMOOTH_POINTS);
    let mut scratch = Vec::with_capacity(group);
    let y: Vec<f64> = values
        .chunks(group)
        .map(|c| {
            scratch.clear();
            scratch.extend(c.iter().map(|v| finite(*v)));
            median(&mut scratch)
        })
        .collect();
    let m = y.len();
    let noise = noise::series(&y).sigma;
    // At both ends receiver filters bend the spectrum by many times the noise. That is no baseline, and followed blindly it
    // would pull the curve along; the ends count only as far as they agree with the rest.
    let edge = m / 40;
    let at_edge = |k: usize| k < edge || k >= m - edge;
    let mut w: Vec<f64> = (0..m).map(|k| if at_edge(k) { 0.0 } else { 1.0 }).collect();
    let mut z = Vec::with_capacity(m);
    for _ in 0..40 {
        if !smooth(&y, &w, stiffness, &mut z) {
            return None;
        }
        // Signals may point down (DEPT, edited spectra). Then both sides are treated alike instead of the lower one being
        // taken for baseline.
        let differences: Vec<f64> = y.iter().zip(&z).map(|(y, z)| y - z).collect();
        let deepest = differences.iter().copied().fold(0.0, f64::min);
        let highest = differences.iter().copied().fold(0.0, f64::max);
        let both = deepest < -12.0 * noise && -deepest > 0.05 * highest;
        let below: Vec<f64> = differences.iter().copied().filter(|d| *d < 0.0).collect();
        let (mean, deviation) = if both || below.len() < 4 {
            let (_, s) = centre_and_spread(differences.iter().copied(), &mut scratch);
            (0.0, s.max(noise))
        } else {
            let mean = below.iter().sum::<f64>() / below.len() as f64;
            let var = below.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / below.len() as f64;
            (mean, var.sqrt())
        };
        if deviation <= 0.0 {
            break;
        }
        let mut change = 0.0;
        let mut size = 0.0;
        for (k, (w, d)) in w.iter_mut().zip(&differences).enumerate() {
            let d = if both || at_edge(k) { d.abs() } else { *d };
            let new = 1.0 / (1.0 + (2.0 * (d - (2.0 * deviation - mean)) / deviation).clamp(-60.0, 60.0).exp());
            change += (new - *w).powi(2);
            size += *w * *w;
            *w = new;
        }
        if change < 1e-6 * size {
            break;
        }
    }
    if z.len() != m {
        return None;
    }
    // straight lines between the middles of the groups
    let middle = |k: usize| {
        let start = k * group;
        (start + (start + group).min(n) - 1) as f64 / 2.0
    };
    let line = (0..n)
        .map(|i| {
            if m == 1 {
                return z[0];
            }
            let k = (i / group).min(m - 1);
            let k = if (i as f64) < middle(k) { k.saturating_sub(1) } else { k }.min(m - 2);
            let (a, b) = (middle(k), middle(k + 1));
            z[k] + (z[k + 1] - z[k]) * (i as f64 - a) / (b - a)
        })
        .collect();
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::tests::gauss;

    fn spectrum(negative: bool) -> (Vec<f64>, Vec<bool>, Vec<f64>) {
        let n = 16384;
        let mut v = gauss(n, 1.0, 11);
        let mut free = vec![true; n];
        let mut roll = Vec::with_capacity(n);
        for (k, centre) in (500..n - 500).step_by(911).enumerate() {
            let sign = if negative && k % 3 == 0 { -1.0 } else { 1.0 };
            let height = sign * [50.0, 400.0, 3000.0][k % 3];
            for i in 0..n {
                let d = (i as f64 - centre as f64) / 4.0;
                v[i] += height / (1.0 + d * d);
                if d.abs() < 40.0 {
                    free[i] = false;
                }
            }
        }
        for (i, v) in v.iter_mut().enumerate() {
            let x = i as f64 / n as f64;
            let b = 20.0 * x * x - 12.0 * x + 5.0 + 6.0 * (4.0 * x).sin();
            roll.push(b);
            *v += b;
        }
        (v, free, roll)
    }

    fn mean_free(v: &[f64], free: &[bool]) -> f64 {
        let (s, n) = v.iter().zip(free).filter(|(_, f)| **f).fold((0.0, 0.0), |(s, n), (v, _)| (s + v, n + 1.0));
        s / n
    }

    #[test]
    fn both_methods_reach_the_tolerance() {
        for negative in [false, true] {
            for method in [Baseline::Polynomial { order: 5 }, Baseline::Smooth { stiffness: 1e6 }] {
                let (mut v, free, _) = spectrum(negative);
                assert!(mean_free(&v, &free) > 3.0, "the test needs a baseline to remove");
                assert!(subtract(&mut v, method));
                let mean = mean_free(&v, &free);
                assert!(mean.abs() < 0.5, "{method:?} negative {negative}: {mean}");
            }
        }
    }

    #[test]
    fn bent_ends_do_not_pull_the_curve() {
        for method in [Baseline::Polynomial { order: 5 }, Baseline::Smooth { stiffness: 1e6 }] {
            let n = 16384;
            let mut v = gauss(n, 1.0, 4);
            for (i, v) in v.iter_mut().enumerate() {
                let from_end = i.min(n - 1 - i) as f64;
                *v -= 80.0 * (-(from_end / 150.0).powi(2)).exp();
                // tall positive lines, so that the ends are not taken for negative signals
                for centre in [6000.0, 9000.0] {
                    *v += 20_000.0 / (1.0 + ((i as f64 - centre) / 2.0).powi(2));
                }
            }
            assert!(subtract(&mut v, method));
            let inner = &v[600..n - 600];
            // near the ends, away from the lines
            for part in [&inner[..1500], &inner[inner.len() - 1500..]] {
                let mean = part.iter().sum::<f64>() / part.len() as f64;
                assert!(mean.abs() < 0.5, "{method:?}: {mean}");
            }
        }
    }

    #[test]
    fn moving_range_is_right() {
        let v = [1.0, 5.0, 2.0, 2.0, 9.0, 0.0, 3.0];
        let expected: Vec<f64> = (0..7usize)
            .map(|i| {
                let w = &v[i.saturating_sub(1)..(i + 2).min(7)];
                w.iter().copied().fold(f64::MIN, f64::max) - w.iter().copied().fold(f64::MAX, f64::min)
            })
            .collect();
        assert_eq!(moving_range(&v, 2), expected);
    }
}
