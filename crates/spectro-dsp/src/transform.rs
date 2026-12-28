//! Fourier transform of one dimension: weighting, zero filling, receiver filter, order of frequencies, phase.

use crate::recipe::DimRecipe;
use crate::window;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::f64::consts::TAU;
use std::sync::Arc;

pub(crate) type C64 = Complex<f64>;

/// How the recorded points of a dimension carry the sign of the frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sampling {
    /// Complex points; positive frequencies at higher ppm.
    Complex,
    /// Complex points; positive frequencies at lower ppm (Bruker data without sign discrimination, `QF`).
    ComplexMirrored,
    /// Real points at twice the rate; the axis begins with frequency 0 at the high-ppm edge (TPPI).
    Real,
    /// As `Real`, but the signs `+ + - -` that shift the carrier to the centre are not applied yet (Bruker `qseq`).
    RealUnsigned,
}

impl Sampling {
    pub(crate) fn is_real(self) -> bool {
        matches!(self, Self::Real | Self::RealUnsigned)
    }

    /// Complex points that `recorded` points of this kind amount to.
    pub(crate) fn complex_points(self, recorded: usize) -> usize {
        if self.is_real() { recorded.div_ceil(2) } else { recorded }
    }
}

/// Everything prepared for transforming many signals of one dimension.
pub(crate) struct Line {
    pub size: usize,
    /// Recorded points that enter the transform.
    pub used: usize,
    sampling: Sampling,
    reverse: bool,
    weights: Vec<f64>,
    rotation: Vec<C64>,
    fft: Arc<dyn Fft<f64>>,
}

/// Buffers of one thread.
pub(crate) struct Work {
    buffer: Vec<C64>,
    scratch: Vec<C64>,
}

pub(crate) struct LineSettings<'a> {
    pub recipe: &'a DimRecipe,
    /// Result of [`choose_size`].
    pub size: usize,
    /// Recorded points available (complex or real, as `sampling` says; pairs count once).
    pub available: usize,
    pub sampling: Sampling,
    /// Spectral width in Hz.
    pub width: f64,
    pub group_delay: f64,
    /// Leave the phases of the recipe out.
    pub unphased: bool,
}

/// Points after zero filling: the wish, or the next power of two that at least doubles the measured points.
pub(crate) fn choose_size(wish: usize, complex_points: usize) -> usize {
    if wish >= 2 {
        wish
    } else {
        complex_points.max(1).saturating_mul(2).checked_next_power_of_two().unwrap_or(2).max(2)
    }
}

/// `exp(-i (phase0 + phase1 (x - pivot)))` for each point of an axis.
pub(crate) fn rotation(size: usize, phase0: f64, phase1: f64, pivot: f64, delay: f64) -> Vec<C64> {
    let step = -(phase1.to_radians() + TAU * delay) / size as f64;
    let start = -(phase0 - phase1 * pivot).to_radians();
    (0..size).map(|i| C64::from_polar(1.0, start + step * i as f64)).collect()
}

impl Line {
    pub(crate) fn new(s: &LineSettings, planner: &mut FftPlanner<f64>) -> Self {
        let LineSettings { recipe, size, available, sampling, width, group_delay, unphased } = *s;
        let length = if sampling.is_real() { 2 * size } else { size };
        let used = recipe.points.unwrap_or(available).clamp(1, available.max(1)).min(length);
        let rate = if sampling.is_real() { 2.0 * width } else { width };
        let mut weights = window::weights(recipe.window, used, rate, group_delay);
        let half_step_late = recipe.phase1.abs() > 90.0;
        let first = recipe.first_point.unwrap_or(if group_delay > 0.0 || half_step_late { 1.0 } else { 0.5 });
        weights[0] *= first;
        if sampling == Sampling::RealUnsigned {
            for (k, w) in weights.iter_mut().enumerate() {
                if k % 4 >= 2 {
                    *w = -*w;
                }
            }
        }
        // Data behind a filter that are sampled as real points have their delay in complex points as well.
        let rotation = if unphased {
            rotation(size, 0.0, 0.0, 0.0, group_delay)
        } else {
            rotation(size, recipe.phase0, recipe.phase1, recipe.pivot, group_delay)
        };
        Self { size, used, sampling, reverse: recipe.reverse, weights, rotation, fft: planner.plan_fft_forward(length) }
    }

    pub(crate) fn work(&self) -> Work {
        let zero = C64::new(0.0, 0.0);
        Work { buffer: vec![zero; self.fft.len()], scratch: vec![zero; self.fft.get_inplace_scratch_len()] }
    }

    fn load(&self, input: impl Fn(usize) -> C64, work: &mut Work) {
        for (k, (slot, w)) in work.buffer.iter_mut().zip(&self.weights).enumerate() {
            *slot = input(k) * *w;
        }
        work.buffer[self.used..].fill(C64::new(0.0, 0.0));
        self.fft.process_with_scratch(&mut work.buffer, &mut work.scratch);
    }

    /// Spectrum of one signal, high ppm first. For [`Sampling::Real`] only the real parts of the input count.
    pub(crate) fn run(&self, input: impl Fn(usize) -> C64, work: &mut Work, out: &mut [C64]) {
        if self.sampling.is_real() {
            self.load(|k| C64::new(input(k).re, 0.0), work);
            for (i, (o, r)) in out.iter_mut().zip(&self.rotation).enumerate() {
                *o = work.buffer[self.real_bin(i)].conj() * *r;
            }
            return;
        }
        self.load(input, work);
        let n = self.size;
        let buffer = &work.buffer[..n];
        if (self.sampling == Sampling::ComplexMirrored) != self.reverse {
            // upwards from -n/2
            let split = n - n / 2;
            for ((o, r), z) in out.iter_mut().zip(&self.rotation).zip(buffer[split..].iter().chain(&buffer[..split])) {
                *o = *z * *r;
            }
        } else {
            // downwards from n/2
            let split = n / 2;
            let downwards = buffer[..=split.min(n - 1)].iter().rev().chain(buffer[split + 1..].iter().rev());
            for ((o, r), z) in out.iter_mut().zip(&self.rotation).zip(downwards) {
                *o = *z * *r;
            }
        }
    }

    fn real_bin(&self, i: usize) -> usize {
        if self.reverse { self.size - i } else { i }
    }

    /// Spectra of two real signals, given as real and imaginary part of the input, with a single transform.
    pub(crate) fn run_two_real(&self, input: impl Fn(usize) -> C64, work: &mut Work, a: &mut [C64], b: &mut [C64]) {
        self.load(input, work);
        let length = work.buffer.len();
        for (i, ((a, b), r)) in a.iter_mut().zip(b.iter_mut()).zip(&self.rotation).enumerate() {
            let bin = self.real_bin(i);
            let (z, m) = (work.buffer[bin], work.buffer[(length - bin) % length].conj());
            // conjugates of the two spectra, see `run`
            *a = ((z + m) * 0.5).conj() * *r;
            *b = ((z - m) * C64::new(0.0, -0.5)).conj() * *r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(size: usize, available: usize, sampling: Sampling, recipe: &DimRecipe) -> Line {
        let settings =
            LineSettings { recipe, size, available, sampling, width: 1000.0, group_delay: 0.0, unphased: false };
        Line::new(&settings, &mut FftPlanner::new())
    }

    fn top(v: &[C64]) -> usize {
        (0..v.len()).max_by(|&a, &b| v[a].norm().total_cmp(&v[b].norm())).unwrap_or(0)
    }

    #[test]
    fn positive_frequencies_come_first() {
        let r = DimRecipe::default();
        for size in [64, 63] {
            let l = line(size, 32, Sampling::Complex, &r);
            let mut out = vec![C64::default(); size];
            // 10 bins above the centre
            l.run(|k| C64::from_polar(1.0, TAU * 10.0 * k as f64 / size as f64), &mut l.work(), &mut out);
            assert_eq!(top(&out), size / 2 - 10);
            let l = line(size, 32, Sampling::ComplexMirrored, &r);
            l.run(|k| C64::from_polar(1.0, TAU * 10.0 * k as f64 / size as f64), &mut l.work(), &mut out);
            assert_eq!(top(&out), size / 2 + 10);
        }
    }

    #[test]
    fn real_sampling_gives_the_same_place_and_phase() {
        let r = DimRecipe::default();
        let size = 256;
        // a line at +0.2 of the width, decaying, 40 degrees off
        let signal = |t: f64| C64::from_polar((-t / 40.0).exp(), TAU * 0.2 * t + 40f64.to_radians());
        let quad = line(size, 256, Sampling::Complex, &r);
        let mut a = vec![C64::default(); size];
        quad.run(|k| signal(k as f64), &mut quad.work(), &mut a);
        // sequential: every half step, alternately both channels, with the signs of the spectrometer
        let sequential = line(size, 512, Sampling::RealUnsigned, &r);
        let mut b = vec![C64::default(); size];
        let raw = |k: usize| {
            let z = signal(k as f64 / 2.0);
            C64::new(if k % 2 == 0 { z.re } else { z.im }, 0.0)
        };
        sequential.run(raw, &mut sequential.work(), &mut b);
        let (i, j) = (top(&a), top(&b));
        assert_eq!(i, j);
        assert!((a[i].arg() - b[j].arg()).abs() < 0.05, "{} {}", a[i].arg(), b[j].arg());
        assert!((a[i].norm() - b[j].norm()).abs() / a[i].norm() < 0.05);
    }

    #[test]
    fn two_real_signals_at_once() {
        let r = DimRecipe { phase0: 30.0, phase1: 77.0, ..DimRecipe::default() };
        let l = line(64, 100, Sampling::Real, &r);
        let x = |k: usize| (k as f64 * 0.7).cos();
        let y = |k: usize| (k as f64 * 1.9).sin();
        let (mut a, mut b) = (vec![C64::default(); 64], vec![C64::default(); 64]);
        l.run_two_real(|k| C64::new(x(k), y(k)), &mut l.work(), &mut a, &mut b);
        let mut single = vec![C64::default(); 64];
        l.run(|k| C64::new(x(k), 0.0), &mut l.work(), &mut single);
        assert!(a.iter().zip(&single).all(|(p, q)| (p - q).norm() < 1e-9));
        l.run(|k| C64::new(y(k), 0.0), &mut l.work(), &mut single);
        assert!(b.iter().zip(&single).all(|(p, q)| (p - q).norm() < 1e-9));
    }

    #[test]
    fn size_is_chosen_with_zero_filling() {
        assert_eq!(choose_size(0, 1000), 2048);
        assert_eq!(choose_size(0, 1024), 2048);
        assert_eq!(choose_size(512, 1024), 512);
        assert_eq!(choose_size(0, 0), 2);
    }
}
