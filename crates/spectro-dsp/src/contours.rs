//! Contour lines of a matrix, for pictures, export and wherever no graphics card draws them.
//!
//! Marching squares with linear interpolation. The segments of each level run with the higher side on their left, so they join to
//! lines by looking up which segment starts on the edge where another one ends.

use crate::error::Result;
use crate::noise::Noise;
use crate::slices::matrix_axes;
use rayon::prelude::*;
use spectro_io::Dataset;
use std::collections::HashMap;
use std::fmt::Write;
use std::hash::{BuildHasherDefault, Hasher};

/// Levels in a constant ratio, `count` above and, if wanted, as many below the noise.
///
/// The first one lies `first` standard deviations away from the middle of the noise, each further one `ratio` times as far.
pub fn levels(noise: &Noise, first: f64, ratio: f64, count: usize, negative: bool) -> Vec<f64> {
    let ratio = if ratio.is_finite() && ratio > 1.0 { ratio } else { 1.4 };
    let above = (0..count.min(200)).map(|k| first.abs() * ratio.powi(k as i32));
    let mut found: Vec<f64> = above.clone().map(|t| noise.level(t)).collect();
    if negative {
        found.extend(above.map(|t| noise.level(-t)));
    }
    found.retain(|l| l.is_finite());
    found
}

/// Lines of one level.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub value: f64,
    /// Points as `[column, row]` in fractional indices of the matrix. A closed line repeats its first point at the end.
    pub lines: Vec<Vec<[f32; 2]>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Contours {
    /// In the order of the levels asked for.
    pub levels: Vec<Level>,
    /// Levels left out, those closest to zero first, because they run through the noise and would give too many segments.
    pub left_out: Vec<f64>,
}

/// Segments above which levels are left out; a drawing of that size takes seconds to render as SVG.
pub const MAX_SEGMENTS: usize = 4_000_000;

/// Contours of a 2D spectrum. Points are fractional indices; [`spectro_io::Axis::value`] turns them into ppm.
pub fn of(data: &Dataset, levels: &[f64]) -> Result<Contours> {
    let (f1, f2) = matrix_axes(data)?;
    Ok(trace(&data.block.re, f1.size, f2.size, levels, MAX_SEGMENTS))
}

/// An edge between two neighbouring points: twice the index of its first point, plus one if it runs downwards.
type Edge = u32;

/// Contours of a matrix given row after row.
pub fn trace(values: &[f64], rows: usize, columns: usize, levels: &[f64], max_segments: usize) -> Contours {
    let empty = |value: &f64| Level { value: *value, lines: vec![] };
    let mut order: Vec<usize> = (0..levels.len()).filter(|k| levels[*k].is_finite()).collect();
    order.sort_by(|a, b| levels[*a].total_cmp(&levels[*b]));
    let sorted: Vec<f64> = order.iter().map(|k| levels[*k]).collect();
    if rows < 2
        || columns < 2
        || values.len() != rows * columns
        || values.len() > (Edge::MAX / 2) as usize
        || sorted.is_empty()
    {
        return Contours { levels: levels.iter().map(empty).collect(), left_out: vec![] };
    }
    const BAND: usize = 16;
    let bands: Vec<Vec<Vec<[Edge; 2]>>> = (0..(rows - 1).div_ceil(BAND))
        .into_par_iter()
        .map(|b| {
            let mut found = vec![Vec::new(); sorted.len()];
            let mut buffers = (vec![0.0; columns], vec![0.0; columns]);
            for i in b * BAND..((b + 1) * BAND).min(rows - 1) {
                row_of_cells(values, columns, i, &sorted, &mut buffers, &mut found);
            }
            found
        })
        .collect();

    // levels in the noise first
    let mut counts: Vec<usize> = (0..sorted.len()).map(|k| bands.iter().map(|b| b[k].len()).sum()).collect();
    let mut by_size: Vec<usize> = (0..sorted.len()).collect();
    by_size.sort_by(|a, b| sorted[*a].abs().total_cmp(&sorted[*b].abs()));
    let mut left_out = Vec::new();
    for k in by_size {
        if counts.iter().sum::<usize>() <= max_segments {
            break;
        }
        counts[k] = 0;
        left_out.push(sorted[k]);
    }

    let mut out: Vec<Level> = levels.iter().map(empty).collect();
    let joined: Vec<(usize, Vec<Vec<[f32; 2]>>)> = (0..sorted.len())
        .into_par_iter()
        .filter(|k| counts[*k] > 0)
        .map(|k| (order[k], join(values, columns, sorted[k], counts[k], bands.iter().map(|b| &b[k]))))
        .collect();
    for (k, lines) in joined {
        out[k].lines = lines;
    }
    Contours { levels: out, left_out }
}

fn row_of_cells(
    values: &[f64],
    columns: usize,
    i: usize,
    levels: &[f64],
    (low, high): &mut (Vec<f64>, Vec<f64>),
    found: &mut [Vec<[Edge; 2]>],
) {
    let upper = &values[i * columns..(i + 1) * columns];
    let lower = &values[(i + 1) * columns..(i + 2) * columns];
    for ((u, l), (a, b)) in upper.iter().zip(lower).zip(low.iter_mut().zip(high.iter_mut())) {
        *a = if u < l { *u } else { *l };
        *b = if u > l { *u } else { *l };
    }
    // the gap around zero without levels is where nearly all cells lie
    let split = levels.partition_point(|l| *l <= 0.0);
    let above = levels.get(split).copied().unwrap_or(f64::INFINITY);
    let below = split.checked_sub(1).map_or(f64::NEG_INFINITY, |k| levels[k]);
    let quiet = |least: f64, most: f64| most < above && least >= below;
    let first = i * columns;
    for c in 0..columns - 1 {
        let least = if low[c] < low[c + 1] { low[c] } else { low[c + 1] };
        let most = if high[c] > high[c + 1] { high[c] } else { high[c + 1] };
        if quiet(least, most) {
            continue;
        }
        let (tl, tr, bl, br) = (upper[c], upper[c + 1], lower[c], lower[c + 1]);
        if !(tl.is_finite() && tr.is_finite() && bl.is_finite() && br.is_finite()) {
            continue;
        }
        let from = levels.partition_point(|l| *l <= least);
        for (k, level) in levels.iter().enumerate().skip(from) {
            if *level > most {
                break;
            }
            let p = (first + c) as Edge;
            let top = 2 * p;
            let left = 2 * p + 1;
            let right = 2 * (p + 1) + 1;
            let bottom = 2 * (p + columns as Edge);
            let inside = |v: f64, bit: u8| if v >= *level { bit } else { 0 };
            let case = inside(tl, 1) | inside(tr, 2) | inside(br, 4) | inside(bl, 8);
            let out = &mut found[k];
            match case {
                1 => out.push([left, top]),
                2 => out.push([top, right]),
                3 => out.push([left, right]),
                4 => out.push([right, bottom]),
                6 => out.push([top, bottom]),
                7 => out.push([left, bottom]),
                8 => out.push([bottom, left]),
                9 => out.push([bottom, top]),
                11 => out.push([bottom, right]),
                12 => out.push([right, left]),
                13 => out.push([right, top]),
                14 => out.push([top, left]),
                5 | 10 => {
                    // a saddle: the middle decides which corners belong together
                    let joined = (tl + tr + bl + br) / 4.0 >= *level;
                    out.extend(match (case, joined) {
                        (5, true) => [[right, top], [left, bottom]],
                        (5, false) => [[left, top], [right, bottom]],
                        (_, true) => [[top, left], [bottom, right]],
                        (_, false) => [[top, right], [bottom, left]],
                    });
                }
                _ => {}
            }
        }
    }
}

/// Spreads the few bits in which edges differ; much faster than the default for this many small keys.
#[derive(Default)]
struct EdgeHasher(u64);

impl Hasher for EdgeHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u32(u32::from(*b));
        }
    }

    fn write_u32(&mut self, v: u32) {
        let h = (self.0 ^ u64::from(v)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ (h >> 32);
    }
}

fn join<'a>(
    values: &[f64],
    columns: usize,
    level: f64,
    count: usize,
    bands: impl Iterator<Item = &'a Vec<[Edge; 2]>>,
) -> Vec<Vec<[f32; 2]>> {
    let mut segments: Vec<[Edge; 2]> = Vec::with_capacity(count);
    bands.for_each(|b| segments.extend_from_slice(b));
    let mut starts: HashMap<Edge, u32, BuildHasherDefault<EdgeHasher>> =
        HashMap::with_capacity_and_hasher(count, BuildHasherDefault::default());
    for (k, s) in segments.iter().enumerate() {
        starts.insert(s[0], k as u32);
    }
    // segments that continue another one; what remains begins at the border of the matrix
    let mut continued = vec![false; segments.len()];
    let next: Vec<u32> = segments
        .iter()
        .map(|s| {
            let n = starts.get(&s[1]).copied().unwrap_or(u32::MAX);
            if n != u32::MAX {
                continued[n as usize] = true;
            }
            n
        })
        .collect();
    let point = |e: Edge| -> [f32; 2] {
        let p = (e / 2) as usize;
        let q = if e % 2 == 0 { p + 1 } else { p + columns };
        let (a, b) = (values[p], values[q]);
        let t = if b == a { 0.5 } else { ((level - a) / (b - a)).clamp(0.0, 1.0) } as f32;
        let (row, column) = ((p / columns) as f32, (p % columns) as f32);
        if e % 2 == 0 { [column + t, row] } else { [column, row + t] }
    };
    let mut used = vec![false; segments.len()];
    let mut lines = Vec::new();
    let begin_open = (0..segments.len()).filter(|k| !continued[*k]).collect::<Vec<_>>();
    for k in begin_open.into_iter().chain(0..segments.len()) {
        if used[k] {
            continue;
        }
        let mut line = vec![point(segments[k][0])];
        let mut at = k;
        loop {
            used[at] = true;
            line.push(point(segments[at][1]));
            let n = next[at] as usize;
            if n >= segments.len() || used[n] {
                break;
            }
            at = n;
        }
        lines.push(line);
    }
    lines
}

/// Leaves out points that lie less than `tolerance` from the line between their neighbours (Douglas-Peucker).
pub fn simplify(line: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut open = vec![(0, line.len() - 1)];
    while let Some((a, b)) = open.pop() {
        let (p, q) = (line[a], line[b]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let length = dx.hypot(dy);
        let mut worst = (0.0, a);
        for (k, r) in line.iter().enumerate().take(b).skip(a + 1) {
            let (x, y) = (r[0] - p[0], r[1] - p[1]);
            let d = if length > 1e-6 { (dx * y - dy * x).abs() / length } else { x.hypot(y) };
            if d > worst.0 {
                worst = (d, k);
            }
        }
        if worst.0 > tolerance {
            keep[worst.1] = true;
            open.push((a, worst.1));
            open.push((worst.1, b));
        }
    }
    line.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// The lines of a level as the `d` attribute of an SVG path. `place` turns a point into drawing coordinates; points closer than
/// `tolerance` drawing units to a straight line are left out.
pub fn svg_path(lines: &[Vec<[f32; 2]>], tolerance: f32, place: impl Fn([f32; 2]) -> [f32; 2]) -> String {
    let mut path = String::new();
    for line in lines {
        let placed: Vec<[f32; 2]> = line.iter().map(|p| place(*p)).collect();
        for (k, p) in simplify(&placed, tolerance).iter().enumerate() {
            let command = if k == 0 { 'M' } else { 'L' };
            // writing to a string cannot fail
            let _ = write!(path, "{command}{:.1} {:.1}", p[0], p[1]);
        }
    }
    path
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn hill(rows: usize, columns: usize, centre: (f64, f64), radius: f64, height: f64) -> Vec<f64> {
        (0..rows * columns)
            .map(|k| {
                let (r, c) = ((k / columns) as f64 - centre.0, (k % columns) as f64 - centre.1);
                height * (1.0 - (r * r + c * c) / (radius * radius))
            })
            .collect()
    }

    #[test]
    fn a_hill_gives_one_closed_circle() {
        let v = hill(60, 80, (30.3, 40.6), 20.0, 1.0);
        let c = trace(&v, 60, 80, &[0.0, 0.75], usize::MAX);
        for (level, radius) in c.levels.iter().zip([20.0f32, 10.0]) {
            assert_eq!(level.lines.len(), 1);
            let line = &level.lines[0];
            assert_eq!(line.first(), line.last(), "closed");
            for p in line {
                let r = (p[0] - 40.6).hypot(p[1] - 30.3);
                assert!((r - radius).abs() < 0.02, "{r} instead of {radius}");
            }
        }
    }

    #[test]
    fn lines_end_only_at_the_border() {
        // a wavy matrix with saddles
        let (rows, columns) = (50, 70);
        let v: Vec<f64> = (0..rows * columns)
            .map(|k| {
                ((k / columns) as f64 * 0.41).sin() * ((k % columns) as f64 * 0.37).cos()
                    + 0.1 * ((k * 7919 % 101) as f64 / 101.0)
            })
            .collect();
        let c = trace(&v, rows, columns, &[-0.6, -0.2, 0.04, 0.3, 0.7], usize::MAX);
        for level in &c.levels {
            assert!(!level.lines.is_empty());
            for line in &level.lines {
                let border = |p: &[f32; 2]| {
                    p[0] == 0.0 || p[1] == 0.0 || p[0] == (columns - 1) as f32 || p[1] == (rows - 1) as f32
                };
                let (a, b) = (line.first().unwrap(), line.last().unwrap());
                assert!(a == b || (border(a) && border(b)), "open line {a:?} {b:?}");
                assert!(line.windows(2).all(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]) < 1.5));
            }
        }
    }

    #[test]
    fn levels_in_the_noise_are_given_up_first() {
        let noise = crate::noise::tests::gauss(200 * 200, 1.0, 3);
        let c = trace(&noise, 200, 200, &[0.5, 3.0], 5000);
        assert_eq!(c.left_out, [0.5]);
        assert!(c.levels[0].lines.is_empty() && !c.levels[1].lines.is_empty());
    }

    #[test]
    fn ratio_of_levels() {
        let l = levels(&Noise { sigma: 2.0, offset: 1.0 }, 10.0, 1.5, 3, true);
        assert_eq!(l, [21.0, 31.0, 46.0, -19.0, -29.0, -44.0]);
    }

    #[test]
    fn simplified_lines_stay_within_the_tolerance() {
        let circle: Vec<[f32; 2]> =
            (0..=360).map(|a| (a as f32).to_radians()).map(|a| [50.0 * a.cos(), 50.0 * a.sin()]).collect();
        let few = simplify(&circle, 0.5);
        assert!(few.len() < 40 && few.len() > 10);
        assert_eq!(
            svg_path(&[vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]], 0.1, |p| [p[0] * 10.0, p[1]]),
            "M0.0 0.0L20.0 2.0"
        );
    }
}
