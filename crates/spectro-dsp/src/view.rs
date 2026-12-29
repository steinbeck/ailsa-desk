//! Fewer numbers for the screen, without losing a line.

use rayon::prelude::*;

/// Lowest and highest value for each column of the screen.
///
/// The section from index `from` to `to` (fractional, in any order, also beyond the ends) is spread over `columns`. Neighbouring
/// columns share the value on their common border, so a curve drawn from vertical strokes has no gaps, and a section with fewer
/// points than columns becomes a straight line between the points. Columns outside the data are `None`.
pub fn envelope(values: &[f64], from: f64, to: f64, columns: usize) -> Vec<Option<[f32; 2]>> {
    if columns == 0 || values.is_empty() || !from.is_finite() || !to.is_finite() {
        return vec![None; columns];
    }
    let last = (values.len() - 1) as f64;
    let between = |x: f64| -> f64 {
        let i = x.floor() as usize;
        let f = x - x.floor();
        let a = values[i.min(values.len() - 1)];
        if f == 0.0 { a } else { a + (values[(i + 1).min(values.len() - 1)] - a) * f }
    };
    let width = (to - from) / columns as f64;
    (0..columns)
        .map(|k| {
            let (a, b) = (from + k as f64 * width, from + (k + 1) as f64 * width);
            let (a, b) = (a.min(b).max(0.0), a.max(b).min(last));
            if a > b {
                return None;
            }
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            let mut take = |v: f64| {
                if v.is_finite() {
                    low = low.min(v);
                    high = high.max(v);
                }
            };
            take(between(a));
            take(between(b));
            let (first, end) = (a.ceil() as usize, b.floor() as usize);
            if first <= end {
                values[first..=end].iter().for_each(|v| take(*v));
            }
            (low <= high).then_some([low as f32, high as f32])
        })
        .collect()
}

/// A matrix at reduced size, row after row.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub rows: usize,
    pub columns: usize,
    pub values: Vec<f32>,
}

/// Halves a matrix again and again until neither side is longer than `smallest`. Of the values that fall together the one
/// furthest from zero is kept with its sign, so no cross-peak disappears when the view is zoomed out. The full matrix is not
/// repeated.
///
/// An odd number of rows or columns is rounded down, as WebGL demands of the reduced copies of a texture. The row or column
/// left over goes into the last one, which then stands for three. So index `i` of the matrix is always found at `i >> n` of
/// copy `n`, or in the last place if that lies beyond.
pub fn pyramid(values: &[f64], rows: usize, columns: usize, smallest: usize) -> Vec<Layer> {
    let mut layers: Vec<Layer> = Vec::new();
    if rows == 0 || columns == 0 || values.len() != rows * columns {
        return layers;
    }
    let smallest = smallest.max(1);
    let (mut r, mut c) = (rows, columns);
    while r.max(c) > smallest {
        let next = match layers.last() {
            None => halve(values, r, c, |v| *v as f32),
            Some(l) => halve(&l.values, r, c, |v| *v),
        };
        (r, c) = (next.rows, next.columns);
        layers.push(next);
    }
    layers
}

fn halve<T: Sync>(values: &[T], rows: usize, columns: usize, read: impl Fn(&T) -> f32 + Sync) -> Layer {
    let (r, c) = ((rows / 2).max(1), (columns / 2).max(1));
    let mut out = vec![0.0f32; r * c];
    // starting from 0 leaves out values that are not numbers
    let largest =
        |some: &[T], so_far: f32| some.iter().map(&read).fold(so_far, |a, v| if v.abs() > a.abs() { v } else { a });
    out.par_chunks_mut(c).enumerate().for_each(|(i, out)| {
        let end = if i + 1 == r { rows } else { 2 * i + 2 };
        for row in values[2 * i * columns..end * columns].chunks_exact(columns) {
            let (pairs, rest) = row.split_at(2 * (c - 1));
            for (o, pair) in out.iter_mut().zip(pairs.as_chunks::<2>().0) {
                *o = largest(pair, *o);
            }
            if let Some(o) = out.last_mut() {
                *o = largest(rest, *o);
            }
        }
    });
    Layer { rows: r, columns: c, values: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_keeps_every_extreme() {
        let mut v = vec![0.0; 10_000];
        v[1234] = 9.0;
        v[8000] = -5.0;
        let e = envelope(&v, 0.0, 9999.0, 300);
        assert_eq!(e.len(), 300);
        let high = e.iter().flatten().map(|m| m[1]).fold(f32::MIN, f32::max);
        let low = e.iter().flatten().map(|m| m[0]).fold(f32::MAX, f32::min);
        assert_eq!((low, high), (-5.0, 9.0));
        let column = e.iter().position(|m| m.is_some_and(|m| m[1] == 9.0));
        assert_eq!(column, Some((1234.0 / 9999.0 * 300.0) as usize));
    }

    #[test]
    fn envelope_of_few_points_is_a_connected_line() {
        let e: Vec<[f32; 2]> = envelope(&[0.0, 1.0, 0.0], 0.0, 2.0, 10).into_iter().flatten().collect();
        assert_eq!(e.len(), 10);
        assert!(e.windows(2).all(|w| w[0][1] >= w[1][0] && w[1][1] >= w[0][0]), "{e:?}");
        assert!((e[0][1] - 0.2).abs() < 1e-6 && (e[4][1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn envelope_outside_the_data_is_empty() {
        let e = envelope(&[1.0, 2.0], -10.0, 1.0, 11);
        assert!(e[..9].iter().all(Option::is_none) && e[10].is_some());
        assert_eq!(envelope(&[], 0.0, 1.0, 3), vec![None; 3]);
        // from right to left as well
        assert_eq!(envelope(&[1.0, 2.0, 3.0], 2.0, 0.0, 1), vec![Some([1.0, 3.0])]);
    }

    #[test]
    fn pyramid_keeps_the_largest_with_its_sign() {
        let (r, c) = (5, 7);
        let mut v = vec![0.5; r * c];
        v[2 * c + 6] = -8.0;
        v[4 * c] = 3.0;
        let layers = pyramid(&v, r, c, 1);
        assert_eq!(layers.iter().map(|l| (l.rows, l.columns)).collect::<Vec<_>>(), [(2, 3), (1, 1)]);
        // What is left over at the end belongs to the last row and the last column.
        assert_eq!(layers[0].values, [0.5, 0.5, 0.5, 3.0, 0.5, -8.0]);
        assert_eq!(layers[1].values, [-8.0]);
    }

    /// WebGL fixes the sizes of the reduced copies of a texture: half, rounded down, at least 1, until both are 1. Any other
    /// size is refused, and the spectrum stays empty.
    #[test]
    fn pyramid_has_the_sizes_a_graphics_card_expects() {
        for (r, c) in
            [(1024, 2048), (820, 1024), (1640, 2048), (6554, 512), (1281, 512), (206, 512), (1, 7), (9, 1), (1, 1)]
        {
            let sizes: Vec<_> = pyramid(&vec![0.0; r * c], r, c, 1).iter().map(|l| (l.rows, l.columns)).collect();
            let levels = r.max(c).ilog2() as usize;
            let expected: Vec<_> = (1..=levels).map(|l| ((r >> l).max(1), (c >> l).max(1))).collect();
            assert_eq!(sizes, expected, "{r} x {c}");
        }
    }

    /// A single peak anywhere, also in the last row and column of an odd matrix, is in every copy: in the cell its index falls
    /// into, or in the last one.
    #[test]
    fn pyramid_loses_no_peak_and_moves_none() {
        for (r, c) in [(5, 7), (8, 13), (1, 11), (31, 3)] {
            for at in 0..r * c {
                let mut v = vec![0.0; r * c];
                v[at] = -4.0;
                for (l, layer) in pyramid(&v, r, c, 1).iter().enumerate() {
                    let (row, column) = (at / c, at % c);
                    let cell = ((row >> (l + 1)).min(layer.rows - 1), (column >> (l + 1)).min(layer.columns - 1));
                    let found: Vec<_> = (0..layer.values.len()).filter(|i| layer.values[*i] != 0.0).collect();
                    assert_eq!(found, [cell.0 * layer.columns + cell.1], "{r} x {c}, peak {row}, {column}, copy {l}");
                }
            }
        }
    }
}
