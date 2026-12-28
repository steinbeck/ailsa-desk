//! Robust statistics shared by the other modules. All of them ignore values that are not numbers.

/// Median; reorders the slice. 0 for an empty one.
pub(crate) fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mid = v.len() / 2;
    let (low, m, _) = v.select_nth_unstable_by(mid, f64::total_cmp);
    let upper = *m;
    if low.len() == mid && v.len() % 2 == 0 {
        let lower = v[..mid].iter().copied().fold(f64::NEG_INFINITY, f64::max);
        0.5 * (lower + upper)
    } else {
        upper
    }
}

/// Factor from the median absolute deviation to the standard deviation of a normal distribution.
pub(crate) const MAD_TO_SIGMA: f64 = 1.482_602_218_505_602;

/// Median and robust standard deviation of the finite values, using `scratch` as work space.
pub(crate) fn centre_and_spread(values: impl Iterator<Item = f64>, scratch: &mut Vec<f64>) -> (f64, f64) {
    scratch.clear();
    scratch.extend(values.filter(|v| v.is_finite()));
    let centre = median(scratch);
    for v in scratch.iter_mut() {
        *v = (*v - centre).abs();
    }
    (centre, MAD_TO_SIGMA * median(scratch))
}

/// `value` if it is a number, otherwise 0.
pub(crate) fn finite(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

/// Offset of the extremum of a parabola through three equidistant points, in steps from the middle one, and its height.
pub(crate) fn parabola(left: f64, middle: f64, right: f64) -> (f64, f64) {
    let curvature = left - 2.0 * middle + right;
    if !curvature.is_finite() || curvature == 0.0 {
        return (0.0, middle);
    }
    let offset = (0.5 * (left - right) / curvature).clamp(-0.5, 0.5);
    (offset, middle - 0.25 * (left - right) * offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_of_even_and_odd() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&mut []), 0.0);
    }

    #[test]
    fn parabola_finds_the_top() {
        let f = |x: f64| 5.0 - (x - 0.3).powi(2);
        let (offset, height) = parabola(f(-1.0), f(0.0), f(1.0));
        assert!((offset - 0.3).abs() < 1e-12 && (height - 5.0).abs() < 1e-12);
    }
}
