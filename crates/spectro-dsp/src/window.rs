//! Window functions with the meaning of `LB`, `GB` and `SSB` in Bruker software.

use crate::recipe::Window;
use std::f64::consts::PI;

/// Weights for `n` points taken at `rate` per second. `start` is the (fractional) index at which the signal begins.
///
/// Behind a digital receiver filter the signal starts `group delay` points late; the points before are the rising half
/// of the filter response. The window is mirrored there, so that the point of time zero gets the weight it is meant to
/// get. That is also what matches the spectra of the vendor best.
pub fn weights(window: Window, n: usize, rate: f64, start: f64) -> Vec<f64> {
    let start = if start.is_finite() && start > 0.0 && start < n as f64 { start } else { 0.0 };
    let rate = if rate.is_finite() && rate > 0.0 { rate } else { 1.0 };
    let length = (n as f64 - start).max(1.0);
    let weight = |k: usize| -> f64 {
        let points = (k as f64 - start).abs();
        let t = points / rate;
        let x = (points / length).min(1.0);
        match window {
            Window::None => 1.0,
            Window::Exponential { hz } => (-PI * hz * t).exp(),
            Window::Gaussian { lb, gb } => {
                // With a positive `lb` the formula would grow without limit. Old Bruker data that name such settings were
                // in fact weighted with the exponential alone.
                if gb > 0.0 && lb < 0.0 { (-PI * lb * t * (1.0 - x / (2.0 * gb))).exp() } else { (-PI * lb * t).exp() }
            }
            Window::Sine { ssb } => bell(x, ssb),
            Window::SineSquared { ssb } => bell(x, ssb).powi(2),
        }
    };
    // exponents of absurd settings must not become infinite
    (0..n).map(|k| weight(k).clamp(-1e30, 1e30)).collect()
}

fn bell(x: f64, ssb: f64) -> f64 {
    let offset = if ssb >= 2.0 { PI / ssb } else { 0.0 };
    ((PI - offset) * x + offset).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_broadens_by_its_name() {
        // after 1/(pi lb) seconds the signal has fallen to 1/e
        let w = weights(Window::Exponential { hz: 2.0 }, 2000, 1000.0, 0.0);
        let k = (1000.0 / (2.0 * PI)).round() as usize;
        assert!((w[k] - (-1.0f64).exp()).abs() < 1e-3);
    }

    #[test]
    fn gauss_has_its_maximum_at_gb() {
        let w = weights(Window::Gaussian { lb: -3.0, gb: 0.25 }, 1000, 500.0, 0.0);
        let top = (0..w.len()).max_by(|&a, &b| w[a].total_cmp(&w[b]));
        assert_eq!(top, Some(250));
    }

    #[test]
    fn positive_lb_never_grows() {
        let w = weights(Window::Gaussian { lb: 0.6, gb: 0.1 }, 1000, 500.0, 0.0);
        assert!(w.windows(2).all(|p| p[1] <= p[0]));
    }

    #[test]
    fn bells_start_where_they_should() {
        assert_eq!(weights(Window::Sine { ssb: 0.0 }, 10, 1.0, 0.0)[0], 0.0);
        let w = weights(Window::SineSquared { ssb: 2.0 }, 100, 1.0, 10.0);
        assert!((w[10] - 1.0).abs() < 1e-12, "maximum at the start of the signal, behind the filter");
        assert!(w[99] < 1e-3);
        assert!((w[5] - w[15]).abs() < 1e-12, "mirrored before it");
    }
}
