//! Linear prediction: continuing a signal that was cut off too early.
//!
//! The indirect dimension of a 2D spectrum rarely gets the number of signals its lines deserve. The software of the
//! spectrometers therefore usually doubles it by prediction, and spectra made without look coarser than those people know. The method
//! here is that of Burg: its predictions never grow, whatever the noise does.

use crate::transform::C64;

/// Buffers for one thread.
#[derive(Default)]
pub(crate) struct Predictor {
    forward: Vec<C64>,
    backward: Vec<C64>,
    coefficients: Vec<C64>,
    previous: Vec<C64>,
}

/// Number of coefficients for `n` measured points: enough for a dozen lines, but well below the number of points.
pub(crate) fn order(n: usize) -> usize {
    (n / 3).min(32)
}

impl Predictor {
    /// Continues `signal`, of which the first `known` values are measured, up to its end.
    pub(crate) fn extend(&mut self, signal: &mut [C64], known: usize) {
        let known = known.min(signal.len());
        let order = order(known);
        if order == 0 || known == signal.len() {
            return;
        }
        let measured = &signal[..known];
        self.forward.clear();
        self.forward.extend_from_slice(measured);
        self.backward.clear();
        self.backward.extend_from_slice(measured);
        self.coefficients.clear();
        for m in 1..=order {
            let pairs = || self.forward[m..].iter().zip(&self.backward[m - 1..known - 1]);
            let (sum, power) = pairs()
                .fold((C64::default(), 0.0), |(s, p), (f, b)| (s + f * b.conj(), p + f.norm_sqr() + b.norm_sqr()));
            if !(power > 0.0 && power.is_finite()) {
                break;
            }
            let reflection = sum * (-2.0 / power);
            self.previous.clone_from(&self.coefficients);
            for (i, c) in self.coefficients.iter_mut().enumerate() {
                *c += reflection * self.previous[m - 2 - i].conj();
            }
            self.coefficients.push(reflection);
            for t in (m..known).rev() {
                let (f, b) = (self.forward[t], self.backward[t - 1]);
                self.forward[t] = f + reflection * b;
                self.backward[t] = b + reflection.conj() * f;
            }
        }
        for t in known..signal.len() {
            let next: C64 = self.coefficients.iter().enumerate().map(|(i, c)| c * signal[t - 1 - i]).sum();
            signal[t] = -next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::tests::gauss;

    fn signal(n: usize, noise: f64) -> Vec<C64> {
        let (a, b) = (gauss(n, noise, 21), gauss(n, noise, 22));
        (0..n)
            .map(|k| {
                let t = k as f64;
                let lines: [(f64, f64, f64); 3] = [(0.31, 1.0, 0.002), (-1.2, 0.7, 0.004), (2.4, 0.5, 0.001)];
                let sum: C64 = lines.iter().map(|(f, h, r)| C64::from_polar(h * (-r * t).exp(), f * t)).sum();
                sum + C64::new(a[k], b[k])
            })
            .collect()
    }

    #[test]
    fn continues_what_was_cut_off() {
        for (noise, allowed) in [(0.0, 0.05), (0.01, 0.12)] {
            let full = signal(256, 0.0);
            let mut cut = signal(256, noise);
            cut[128..].fill(C64::default());
            Predictor::default().extend(&mut cut, 128);
            let missing: f64 = full[128..].iter().zip(&cut[128..]).map(|(a, b)| (a - b).norm_sqr()).sum();
            let size: f64 = full[128..].iter().map(|a| a.norm_sqr()).sum();
            assert!((missing / size).sqrt() < allowed, "noise {noise}: {}", (missing / size).sqrt());
        }
    }

    #[test]
    fn noise_alone_does_not_grow() {
        let mut v: Vec<C64> = gauss(1024, 1.0, 9).into_iter().map(|x| C64::new(x, -x)).collect();
        let largest = v[..64].iter().map(|z| z.norm()).fold(0.0, f64::max);
        Predictor::default().extend(&mut v, 64);
        assert!(v[64..].iter().all(|z| z.norm() < 1.5 * largest));
        // too short or silent signals stay as they are
        let mut silent = vec![C64::default(); 8];
        Predictor::default().extend(&mut silent, 4);
        assert!(silent.iter().all(|z| z.norm() == 0.0));
    }
}
