//! How pairs of rows encode the indirect dimension, found out from the numbers themselves.
//!
//! JEOL files state neither in their head nor reliably in the name of the sequence whether a pair of rows is cosine and sine
//! or echo and antiecho: `hsqcad_auto` is the former, `hsqc`, `hsqc_dec_en` and `roesy_pfg_phase` are the latter, with heads
//! that agree byte by byte. Read the wrong way, every signal gets a mirror image.

use crate::data::Encoding2D;
use crate::formats::quadrants::Quadrants;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

/// More than these change nothing in the answer.
const POINTS_MAX: usize = 4096;
const PAIRS_MAX: usize = 512;
const PLACES: usize = 32;
/// In 17 measurements of five sequences States stayed below -0.35 and echo/antiecho above 0.65.
const DECISIVE: f64 = 0.15;

/// [`Encoding2D::States`], [`Encoding2D::EchoAntiecho`] or nothing if the data do not decide.
///
/// At the shift of a signal in the direct dimension, call the two values of increment k a and b. With cosine and sine both
/// only change size and sign, so the sum of a² over all increments is as large as the sum of |a|². With echo and antiecho
/// they turn, in opposite directions: the squares cancel, but the products a·b all point the same way.
pub fn recognise(data: &Quadrants, direct_is_time: bool) -> Option<Encoding2D> {
    let (ri, ir, ii) = (data.ri.as_ref()?, data.ir.as_ref()?, data.ii.as_ref()?);
    let columns = data.columns.max(1);
    let points = columns.min(POINTS_MAX);
    if points < 16 || data.rows < 4 {
        return None;
    }
    let transform = FftPlanner::<f64>::new().plan_fft_forward(points);
    let spectra = |re: &[f64], im: &[f64]| -> Vec<Vec<Complex<f64>>> {
        let rows = re.chunks_exact(columns).zip(im.chunks_exact(columns)).take(PAIRS_MAX);
        rows.map(|(re, im)| {
            let angle = if direct_is_time { std::f64::consts::FRAC_PI_2 / points as f64 } else { 0.0 };
            let window = |k: usize| (angle * k as f64).cos();
            let row = re.iter().zip(im).take(points).enumerate();
            let mut row: Vec<_> = row.map(|(k, (re, im))| Complex::new(*re, *im) * window(k)).collect();
            if direct_is_time {
                transform.process(&mut row);
            }
            row
        })
        .collect()
    };
    let (first, second) = (spectra(&data.rr, ri), spectra(ir, ii));

    // Sums over the increments at each place of the direct dimension.
    #[derive(Default, Clone, Copy)]
    struct Sums {
        a: f64,
        b: f64,
        aa: Complex<f64>,
        bb: Complex<f64>,
        ab: Complex<f64>,
    }
    let mut sums = vec![Sums::default(); points];
    for (a, b) in first.iter().zip(&second) {
        for ((sum, a), b) in sums.iter_mut().zip(a).zip(b) {
            sum.a += a.norm_sqr();
            sum.b += b.norm_sqr();
            sum.aa += a * a;
            sum.bb += b * b;
            sum.ab += a * b;
        }
    }
    sums.sort_by(|x, y| (y.a + y.b).total_cmp(&(x.a + x.b)));
    let strongest = sums.get(..PLACES.min(points / 4))?;
    let total = |part: fn(&Sums) -> f64| strongest.iter().map(part).sum::<f64>();
    let steady = total(|s| s.aa.norm() + s.bb.norm()) / total(|s| s.a + s.b);
    let opposite = total(|s| s.ab.norm()) / total(|s| (s.a * s.b).sqrt());
    let score = opposite - steady;
    if score > DECISIVE {
        Some(Encoding2D::EchoAntiecho)
    } else if score < -DECISIVE {
        Some(Encoding2D::States)
    } else {
        // Also if nothing but zeros were recorded.
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Signals at (indirect, direct) frequencies per row and point, some noise, and increments at the given places.
    fn data(signals: &[(f64, f64)], echo: bool, noise: f64, increments: &[usize]) -> Quadrants {
        const COLUMNS: usize = 256;
        let part = || Vec::with_capacity(increments.len() * COLUMNS);
        let (mut rr, mut ri, mut ir, mut ii) = (part(), part(), part(), part());
        let mut state = 1u64;
        let mut random = || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            noise * ((state >> 33) as f64 / f64::from(1u32 << 31) - 0.5)
        };
        for &k in increments {
            for t in 0..COLUMNS {
                let (mut a, mut b) = (Complex::new(random(), random()), Complex::new(random(), random()));
                for (n, (nu1, nu2)) in signals.iter().enumerate() {
                    let direct = Complex::from_polar((-(t as f64) / 80.0).exp(), TAU * nu2 * t as f64 + n as f64);
                    let turn = Complex::from_polar(1.0, TAU * nu1 * k as f64);
                    let (first, second) =
                        if echo { (turn, turn.conj()) } else { (Complex::from(turn.re), Complex::from(turn.im)) };
                    a += direct * first;
                    b += direct * second;
                }
                rr.push(a.re);
                ri.push(a.im);
                ir.push(b.re);
                ii.push(b.im);
            }
        }
        Quadrants { rows: increments.len(), columns: COLUMNS, rr, ri: Some(ri), ir: Some(ir), ii: Some(ii) }
    }

    const SIGNALS: [(f64, f64); 4] = [(0.21, 0.11), (-0.34, 0.27), (0.08, -0.19), (-0.13, -0.4)];

    #[test]
    fn both_kinds_are_told_apart_with_noise_and_with_gaps() {
        let all: Vec<usize> = (0..48).collect();
        let some = [0, 2, 3, 7, 8, 11, 17, 20, 26, 31, 39, 47];
        for increments in [&all[..], &some] {
            for noise in [0.0, 2.0] {
                let found = |echo| recognise(&data(&SIGNALS, echo, noise, increments), true);
                assert_eq!(found(false), Some(Encoding2D::States), "{} increments", increments.len());
                assert_eq!(found(true), Some(Encoding2D::EchoAntiecho), "{} increments", increments.len());
            }
        }
    }

    #[test]
    fn nothing_is_claimed_without_evidence() {
        let all: Vec<usize> = (0..48).collect();
        for echo in [false, true] {
            assert_eq!(recognise(&data(&[], echo, 1.0, &all), true), None, "noise only");
            assert_eq!(recognise(&data(&[], echo, 0.0, &all), true), None, "zeros");
            assert_eq!(recognise(&data(&SIGNALS, echo, 0.0, &all[..3]), true), None, "three increments");
        }
        // In the middle of the indirect axis nothing turns.
        assert_eq!(recognise(&data(&[(0.0, 0.2)], true, 0.0, &all), true), None, "signal in the middle");
    }
}
