//! The conventions for raw data as written down at `Block` and `Encoding2D`, in executable form.
//!
//! [`strongest`] transforms a data set exactly as the documentation says and returns where its strongest signal lies. A
//! reader follows the conventions if this is the place where the vendor's software shows it. The sums are written out one
//! by one, on purpose without any code of `spectro-dsp`, so that both can be checked against each other.

#![allow(dead_code, clippy::cast_precision_loss, clippy::indexing_slicing, clippy::unwrap_used)]

use spectro_io::{Axis, Dataset, Encoding2D};
use std::f64::consts::TAU;

type Complex = (f64, f64);

/// `z * exp(i angle)`
fn turned(z: Complex, angle: f64) -> Complex {
    let (sin, cos) = angle.sin_cos();
    (z.0 * cos - z.1 * sin, z.0 * sin + z.1 * cos)
}

fn add(a: Complex, b: Complex) -> Complex {
    (a.0 + b.0, a.1 + b.1)
}

fn power(z: Complex) -> f64 {
    z.0 * z.0 + z.1 * z.1
}

/// Distance of a shift from the centre of the axis in Hz, positive towards higher shift.
fn distance(axis: &Axis, shift: f64) -> f64 {
    (shift - axis.centre_ppm.unwrap()) * axis.reference_mhz.unwrap()
}

/// Falls to zero at the end of the data, so that cut-off signals do not spread over the spectrum.
fn window(index: usize, size: usize) -> f64 {
    (std::f64::consts::FRAC_PI_2 * index as f64 / size as f64).cos()
}

/// One row at one shift of the direct dimension.
fn direct(data: &Dataset, row: usize, shift: f64) -> Complex {
    let axis = data.axes.last().unwrap();
    let n = axis.size;
    let nu = distance(axis, shift);
    let values = row * n..(row + 1) * n;
    let re = &data.block.re[values.clone()];
    let mut sum = (0.0, 0.0);
    if let Some(im) = &data.block.im {
        for (k, z) in re.iter().copied().zip(im[values].iter().copied()).enumerate() {
            let t = (k as f64 - axis.group_delay.unwrap_or(0.0)) * axis.step;
            sum = add(sum, turned((z.0 * window(k, n), z.1 * window(k, n)), -TAU * nu * t));
        }
        return sum;
    }
    let apparent = axis.width_hz.unwrap() / 2.0 - nu;
    for (k, value) in re.iter().enumerate() {
        let sign = if k % 4 < 2 { 1.0 } else { -1.0 };
        sum = add(sum, turned((sign * value * window(k, n), 0.0), -TAU * apparent * k as f64 * axis.step));
    }
    (sum.0, -sum.1)
}

/// All rows, already transformed at one shift of the direct dimension, at one shift of the indirect dimension.
fn indirect(axis: &Axis, rows: &[Complex], shift: f64) -> f64 {
    let nu = distance(axis, shift);
    let apparent = axis.width_hz.unwrap() / 2.0 - nu;
    let at = |k: usize| axis.sampling.as_ref().map_or(k, |s| s.positions[k]);
    let grid = |per_increment: usize| axis.sampling.as_ref().map_or(rows.len() / per_increment, |s| s.grid);
    let single = |angle: &dyn Fn(f64) -> f64| {
        let term = |(r, z): (usize, &Complex)| {
            let w = window(at(r), grid(1));
            turned((z.0 * w, z.1 * w), angle(at(r) as f64 * axis.step))
        };
        power(rows.iter().enumerate().map(term).fold((0.0, 0.0), add))
    };
    let pairs = |combine: &dyn Fn(usize, Complex, Complex, f64) -> Complex| {
        let term = |(k, pair): (usize, &[Complex; 2])| {
            let (k, w) = (at(k), window(at(k), grid(2)));
            combine(k, (pair[0].0 * w, pair[0].1 * w), (pair[1].0 * w, pair[1].1 * w), 2.0 * k as f64 * axis.step)
        };
        rows.as_chunks::<2>().0.iter().enumerate().map(term).fold((0.0, 0.0), add)
    };
    // a + i b
    let quadrature = |a: Complex, b: Complex| (a.0 - b.1, a.1 + b.0);
    match axis.encoding.unwrap() {
        Encoding2D::Qf => single(&|t| TAU * nu * t),
        Encoding2D::Tppi => single(&|t| -TAU * apparent * t),
        Encoding2D::Qsec => unimplemented!("no data at hand"),
        Encoding2D::States => power(pairs(&|_, a, b, t| turned(quadrature(a, b), -TAU * nu * t))),
        Encoding2D::StatesTppi => power(pairs(&|k, a, b, t| {
            let half_turn = if k % 2 == 1 { std::f64::consts::PI } else { 0.0 };
            turned(quadrature(a, b), half_turn - TAU * nu * t)
        })),
        Encoding2D::EchoAntiecho => {
            power(pairs(&|_, a, _, t| turned(a, TAU * nu * t))) + power(pairs(&|_, _, b, t| turned(b, -TAU * nu * t)))
        }
    }
}

/// Shifts across the spectral width, highest first.
fn shifts(axis: &Axis, count: usize) -> Vec<f64> {
    let width = axis.width_hz.unwrap() / axis.reference_mhz.unwrap();
    (0..count).map(|i| axis.centre_ppm.unwrap() + width * (0.5 - (i as f64 + 0.5) / count as f64)).collect()
}

/// Phase of the first row at a shift of the direct dimension, in turns. It is the same for all signals only if the delay of
/// the digital filter is right.
pub fn phase(data: &Dataset, shift: f64) -> f64 {
    let z = direct(data, 0, shift);
    z.1.atan2(z.0) / TAU
}

/// Height of the first row at a shift of the direct dimension.
pub fn magnitude(data: &Dataset, shift: f64) -> f64 {
    power(direct(data, 0, shift)).sqrt()
}

/// Intensity (as power) of raw two-dimensional data at a pair of shifts, indirect dimension first.
pub fn intensity(data: &Dataset, at: (f64, f64)) -> f64 {
    let rows: Vec<Complex> = (0..data.axes[0].size).map(|r| direct(data, r, at.1)).collect();
    indirect(&data.axes[0], &rows, at.0)
}

/// Shifts of the strongest signal, indirect dimension first.
pub fn strongest(data: &Dataset) -> (f64, f64) {
    let mut best = (0.0, (0.0, 0.0));
    let across = shifts(&data.axes[0], 2 * data.axes[0].size.max(64));
    for x in shifts(&data.axes[1], data.axes[1].size.min(256)) {
        let rows: Vec<Complex> = (0..data.axes[0].size).map(|r| direct(data, r, x)).collect();
        for &y in &across {
            let found = indirect(&data.axes[0], &rows, y);
            if found > best.0 {
                best = (found, (y, x));
            }
        }
    }
    best.1
}

/// The same place with the indirect axis turned round.
pub fn mirrored(data: &Dataset, at: (f64, f64)) -> (f64, f64) {
    (2.0 * data.axes[0].centre_ppm.unwrap() - at.0, at.1)
}
