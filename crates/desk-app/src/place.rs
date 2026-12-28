//! Positions on an axis, also where the points do not lie at equal distances (mass spectra).

use spectro_io::Dataset;

/// Fractional index of a position. Beyond the ends it goes on as the axis would.
pub fn index(data: &Dataset, dimension: usize, position: f64) -> f64 {
    let Some(axis) = data.axes.get(dimension) else { return 0.0 };
    let Some(x) = irregular(data) else { return axis.index(position) };
    let rising = x.first() <= x.last();
    let after = x.partition_point(|v| if rising { *v < position } else { *v > position });
    match (after.checked_sub(1).and_then(|i| x.get(i)), x.get(after)) {
        (Some(a), Some(b)) if a != b => after as f64 - 1.0 + (position - a) / (b - a),
        (None, Some(first)) if position == *first => 0.0,
        (None, _) => -1.0,
        (Some(_), None) => x.len() as f64,
        _ => after as f64,
    }
}

/// Position of a fractional index.
pub fn value(data: &Dataset, dimension: usize, index: f64) -> f64 {
    let Some(axis) = data.axes.get(dimension) else { return 0.0 };
    let Some(x) = irregular(data) else { return axis.value(index) };
    let last = x.len().saturating_sub(1);
    let i = index.clamp(0.0, last as f64);
    let (a, b) = (i.floor() as usize, (i.floor() as usize + 1).min(last));
    let (p, q) = (x.get(a).copied().unwrap_or(0.0), x.get(b).copied().unwrap_or(0.0));
    p + (q - p) * (i - i.floor())
}

fn irregular(data: &Dataset) -> Option<&Vec<f64>> {
    data.x.as_ref().filter(|x| data.dimensions() == 1 && !x.is_empty())
}
