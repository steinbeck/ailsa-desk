//! The signal somebody means who points at a spectrum.

use crate::error::{Error, Result};
use crate::noise::Noise;
use crate::peaks::maxima;
use crate::stats::finite;
use serde::{Deserialize, Serialize};
use spectro_io::Dataset;

/// The top of a signal, or the highest point where there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summit {
    /// Position in axis units, slowest dimension first, interpolated between the points.
    pub at: Vec<f64>,
    /// Signed height in units of the data.
    pub height: f64,
    /// Height in standard deviations of the noise.
    pub snr: f64,
    /// Higher than noise alone reaches among as many points.
    pub stands_out: bool,
}

/// Parts of the reach that are searched one after the other, and the least height in standard deviations of the noise: what lies
/// close by wins over something higher further away. With a reach of 12 pixels the first step is the pixel somebody aimed at.
/// There only what is a signal beyond doubt counts, or a spike of the noise would win over the line on the next pixel.
const NEARER: [(f64, f64); 6] =
    [(1.0 / 12.0, SURE), (1.0 / 6.0, SURE), (1.0 / 6.0, 0.0), (1.0 / 3.0, 0.0), (2.0 / 3.0, 0.0), (1.0, 0.0)];
const SURE: f64 = 8.0;

/// Height noise is not expected to reach among so many points. Gaussian noise reaches about `sqrt(2 ln n)`.
fn beyond_noise(points: usize) -> f64 {
    ((2.0 * (points.max(1) as f64).ln()).sqrt() + 1.2).max(3.0)
}

/// The top of the signal nearest to `at`, at most `reach` away in each dimension (axis units), of either sign.
///
/// `reach` should come from what a person can aim at. In a spectrum of 64 000 points a pixel of the screen covers sixty of them, so
/// the point under the pointer says nothing about the line that is drawn there. From the flank of a line that is wider than that the
/// search goes uphill to its top.
pub fn nearest(data: &Dataset, at: &[f64], reach: &[f64], noise: Noise) -> Result<Summit> {
    let shape = data.shape();
    if at.len() != shape.len() || reach.len() != shape.len() || shape.is_empty() || shape.len() > 2 {
        return Err(Error::Dimensions(at.len()));
    }
    if data.block.re.len() != shape.iter().product::<usize>() || shape.contains(&0) {
        return Err(Error::Inconsistent);
    }
    if at.iter().any(|v| !v.is_finite()) || reach.iter().any(|v| v.is_nan()) {
        return Err(Error::OutOfRange);
    }
    // a 1D spectrum is a matrix of one row
    let whole = |d: usize| data.axes[d].index(at[d]).round().clamp(0.0, (shape[d] - 1) as f64) as usize;
    let points = |d: usize| (reach[d] / data.axes[d].step).abs().clamp(0.0, shape[d] as f64);
    let (rows, columns, here, far) = match shape.as_slice() {
        [n] => (1, *n, [0, whole(0)], [0.0, points(0)]),
        _ => (shape[0], shape[1], [whole(0), whole(1)], [points(0), points(1)]),
    };
    let map = Map { values: &data.block.re, rows, columns, noise };
    let window = |share: f64| far.map(|f| if f > 0.0 { (f * share).ceil().max(1.0) as usize } else { 0 });
    // on the flank of a high line a small bump further down is not what is meant, unless it was aimed at
    let aimed = window(NEARER[0].0);
    let ground = map.height(map.highest(here, aimed));
    let found = NEARER.into_iter().find_map(|(share, least)| {
        let top = map.top(here, window(share), least)?;
        (window(share) == aimed || map.height(top) >= ground).then_some(top)
    });
    let (top, stands_out) = match found {
        Some(top) => (top, true),
        None => {
            let all = window(1.0);
            let highest = map.highest(here, all);
            let count = (2 * all[0] + 1) * (2 * all[1] + 1);
            // no top within reach, but no noise either: the flank of something wide
            if map.snr(highest) >= 2.0 * beyond_noise(count) {
                let from = if map.snr(here) >= beyond_noise(count) { here } else { highest };
                (map.uphill(from, window(1.0 / 6.0).map(|w| w.max(3)), map.sign(from)), true)
            } else {
                (highest, false)
            }
        }
    };
    let offsets = [map.offset(top, columns, rows > 1), map.offset(top, 1, true)];
    let position = |d: usize, k: usize| data.axes[d].value(top[k] as f64 + offsets[k]);
    let at = if rows > 1 || shape.len() == 2 { vec![position(0, 0), position(1, 1)] } else { vec![position(0, 1)] };
    Ok(Summit { at, height: map.value(top), snr: map.snr(top), stands_out })
}

struct Map<'a> {
    values: &'a [f64],
    rows: usize,
    columns: usize,
    noise: Noise,
}

type Place = [usize; 2];

impl Map<'_> {
    fn value(&self, p: Place) -> f64 {
        self.values.get(p[0] * self.columns + p[1]).map_or(0.0, |v| finite(*v))
    }

    fn snr(&self, p: Place) -> f64 {
        self.noise.ratio(self.value(p))
    }

    fn sign(&self, p: Place) -> f64 {
        if self.value(p) < self.noise.offset { -1.0 } else { 1.0 }
    }

    fn around(&self, p: Place, reach: Place) -> [std::ops::Range<usize>; 2] {
        let part = |i: usize, r: usize, n: usize| i.saturating_sub(r)..(i + r + 1).min(n);
        [part(p[0], reach[0], self.rows), part(p[1], reach[1], self.columns)]
    }

    fn highest(&self, p: Place, reach: Place) -> Place {
        let [rows, columns] = self.around(p, reach);
        let all = rows.flat_map(|r| columns.clone().map(move |c| [r, c]));
        all.max_by(|a, b| self.height(*a).total_cmp(&self.height(*b))).unwrap_or(p)
    }

    /// Distance from the noise, whatever the sign.
    fn height(&self, p: Place) -> f64 {
        (self.value(p) - self.noise.offset).abs()
    }

    /// The highest maximum above the noise in a window, if it has at least `least` standard deviations.
    fn top(&self, p: Place, reach: Place, least: f64) -> Option<Place> {
        let least = beyond_noise((2 * reach[0] + 1) * (2 * reach[1] + 1)).max(least) * self.noise.sigma;
        let [rows, columns] = self.around(p, reach);
        if self.rows == 1 {
            // what noise puts on the flank of a line does not rise far above it; a few points more show the valleys
            let [_, wide] = self.around(p, [0, reach[1] + 8]);
            let tops = [1.0, -1.0].into_iter().flat_map(|sign| {
                let y: Vec<f64> = wide.clone().map(|c| (self.value([0, c]) - self.noise.offset) * sign).collect();
                maxima(&y, least.max(f64::MIN_POSITIVE), 3.0 * self.noise.sigma)
            });
            let tops = tops.map(|t| [0, wide.start + t.index.round() as usize]).filter(|t| columns.contains(&t[1]));
            return tops.max_by(|a, b| self.height(*a).total_cmp(&self.height(*b)));
        }
        let is_top = |t: &Place| {
            let h = self.height(*t);
            h >= least && h > 0.0 && self.height(self.highest(*t, [1, 1])) <= h
        };
        let all = rows.flat_map(|r| columns.clone().map(move |c| [r, c]));
        all.filter(is_top).max_by(|a, b| self.height(*a).total_cmp(&self.height(*b)))
    }

    /// Goes up in steps of at most `step` until nothing around is higher.
    fn uphill(&self, from: Place, step: Place, sign: f64) -> Place {
        let mut here = from;
        for _ in 0..self.values.len() {
            let [rows, columns] = self.around(here, if self.rows == 1 { [0, step[1]] } else { step });
            let all = rows.flat_map(|r| columns.clone().map(move |c| [r, c]));
            let next = all.max_by(|a, b| (sign * self.value(*a)).total_cmp(&(sign * self.value(*b)))).unwrap_or(here);
            if sign * self.value(next) <= sign * self.value(here) {
                break;
            }
            here = next;
        }
        here
    }

    /// Distance of the top of a parabola from a point, along the axis whose points lie `stride` apart.
    fn offset(&self, p: Place, stride: usize, wanted: bool) -> f64 {
        let i = p[0] * self.columns + p[1];
        let along = if stride == 1 { (p[1], self.columns) } else { (p[0], self.rows) };
        if !wanted || along.0 == 0 || along.0 + 1 >= along.1 {
            return 0.0;
        }
        let get = |i: usize| self.values.get(i).map_or(0.0, |v| finite(*v));
        let (a, b, c) = (get(i - stride), get(i), get(i + stride));
        let bend = a - 2.0 * b + c;
        if bend == 0.0 { 0.0 } else { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::noise::tests::gauss;
    use crate::peaks::tests::lines;
    use spectro_io::{Axis, Block, Domain, Experiment, Unit};

    const NOISE: Noise = Noise { sigma: 1.0, offset: 0.0 };

    fn aim(data: &Dataset, at: f64, reach: f64) -> Summit {
        nearest(data, &[at], &[reach], NOISE).unwrap()
    }

    /// 60 000 points of 0.1 Hz at 300 MHz on 900 pixels: 0.022 ppm for each.
    #[test]
    fn a_line_is_hit_from_every_pixel_it_is_drawn_on() {
        let wanted = [15.31, 14.02, 9.5, 9.42, 3.3];
        let l: Vec<(f64, f64, f64)> =
            wanted.iter().zip([40.0, 300.0, 12.0, 900.0, -60.0]).map(|(p, h)| (*p, h, 1.0)).collect();
        let data = lines("13C", 20.0, 60000, 1.0, &l);
        let pixel = 20.0 / 900.0;
        for (at, height) in wanted.iter().zip([40.0, 300.0, 12.0, 900.0, -60.0]) {
            for off in [-1.4, -0.5, 0.0, 0.5, 1.4] {
                let s = aim(&data, at + off * pixel, 12.0 * pixel);
                assert!((s.at[0] - at).abs() < 0.001 && s.stands_out, "{at} from {off} pixels: {s:?}");
                assert!((s.height / height - 1.0).abs() < 0.3, "{s:?}");
            }
        }
        // an unsteady hand
        for off in [-11.0, -7.0, 3.0, 6.0, 10.5] {
            assert!((aim(&data, 14.02 + off * pixel, 12.0 * pixel).at[0] - 14.02).abs() < 0.001, "{off}");
        }
        assert!(!aim(&data, 14.02 + 14.0 * pixel, 12.0 * pixel).stands_out);
        // two pixels beside a line twenty times as high
        let data2 = lines("13C", 20.0, 60000, 1.0, &[(9.5, 40.0, 1.0), (9.5 - 1.8 * pixel, 800.0, 1.0)]);
        for off in [-0.5, 0.0, 0.5] {
            assert!((aim(&data2, 9.5 + off * pixel, 12.0 * pixel).at[0] - 9.5).abs() < 0.001, "{off}");
        }
        // close by wins over higher further away
        assert!((aim(&data, 9.5, 12.0 * pixel).at[0] - 9.5).abs() < 0.001);
        assert!((aim(&data, 9.44, 12.0 * pixel).at[0] - 9.42).abs() < 0.001);
    }

    #[test]
    fn noise_is_not_taken_for_a_signal() {
        for (size, reach) in [(60000, 0.27), (60000, 0.02), (6000, 0.004)] {
            let data = lines("13C", 20.0, size, 1.0, &[]);
            let places = (1..200).map(|k| 20.0 - f64::from(k) * 0.0998 * size as f64 / 60000.0);
            let taken = places.filter(|at| aim(&data, *at, reach).stands_out).count();
            assert!(taken <= 4, "{taken} of 199 with {size} points and a reach of {reach}");
        }
    }

    #[test]
    fn the_flank_of_a_wide_line_leads_to_its_top() {
        let data = lines("1H", 5.0, 6000, 1.0, &[(4.0, 5000.0, 60.0)]);
        let s = aim(&data, 4.09, 0.01);
        assert!((s.at[0] - 4.0).abs() < 0.01 && s.stands_out, "{s:?}");
        // a small line further down the flank does not catch the click
        let data = lines("1H", 5.0, 6000, 1.0, &[(4.0, 5000.0, 60.0), (4.15, 400.0, 2.0)]);
        assert!((aim(&data, 4.1, 0.06).at[0] - 4.0).abs() < 0.01);
        assert!((aim(&data, 4.15, 0.06).at[0] - 4.15).abs() < 0.001);
    }

    #[test]
    fn cross_peaks_of_both_signs() {
        let axis = |size: usize, first: f64, step: f64| Axis::new(size, Domain::Frequency, Unit::Ppm, first, step);
        let (f1, f2) = (axis(256, 160.0, -0.625), axis(1024, 10.0, -0.01));
        let mut re = gauss(256 * 1024, 1.0, 3);
        let peaks = [(100.3, 5.004, 80.0), (60.2, 2.0, -50.0), (60.2, 2.06, 30.0)];
        for (r, row) in re.chunks_mut(1024).enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                for (y, x, h) in peaks {
                    let d = ((f1.value(r as f64) - y) / 0.8).powi(2) + ((f2.value(c as f64) - x) / 0.012).powi(2);
                    *v += h / (1.0 + d);
                }
            }
        }
        let data = Dataset::new(vec![f1, f2], Block::real(re), Experiment::unknown());
        for (y, x, h) in peaks {
            let s = nearest(&data, &[y + 0.9, x - 0.012], &[4.0, 0.08], NOISE).unwrap();
            assert!((s.at[0] - y).abs() < 0.4 && (s.at[1] - x).abs() < 0.006, "{y} {x}: {s:?}");
            assert!(s.height * h > 0.0 && s.stands_out, "{s:?}");
        }
        assert!(!nearest(&data, &[30.0, 8.0], &[4.0, 0.08], NOISE).unwrap().stands_out);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let data = lines("1H", 5.0, 600, 1.0, &[]);
        assert!(nearest(&data, &[4.0, 3.0], &[0.1, 0.1], NOISE).is_err());
        assert!(nearest(&data, &[f64::NAN], &[0.1], NOISE).is_err());
        assert!(nearest(&data, &[4.0], &[f64::NAN], NOISE).is_err());
        for (at, reach) in [(400.0, 1.0), (-400.0, 1e300), (4.99, 0.0)] {
            assert!(nearest(&data, &[at], &[reach], NOISE).unwrap().at[0].is_finite());
        }
    }
}
