//! Changes to a finished spectrum: where 0 ppm lies, and its phase.

use crate::error::{Error, Result};
use crate::stats::finite;
use crate::transform::{C64, rotation};
use rayon::prelude::*;
use rustfft::FftPlanner;
use spectro_io::{Dataset, Domain};

/// Adds `ppm` to every position of an axis (0 is the slowest).
pub fn shift(data: &mut Dataset, axis: usize, ppm: f64) -> Result<()> {
    if !ppm.is_finite() {
        return Err(Error::Setting("the shift is not a number".into()));
    }
    let count = data.axes.len();
    let axis = data.axes.get_mut(axis).ok_or(Error::Dimensions(count))?;
    if axis.domain != Domain::Frequency {
        return Err(Error::NotFrequency);
    }
    axis.first += ppm;
    axis.centre_ppm = axis.centre_ppm.map(|c| c + ppm);
    Ok(())
}

/// Shifts an axis so that what appears at `seen` lies at `wanted`; returns the shift.
pub fn calibrate(data: &mut Dataset, axis: usize, seen: f64, wanted: f64) -> Result<f64> {
    shift(data, axis, wanted - seen)?;
    Ok(wanted - seen)
}

/// Turns the phase of a finished spectrum along one axis.
///
/// Uses the imaginary part of the data where there is one that belongs to the axis. Otherwise it is computed from the real part, which is
/// exact only if the signal had been zero-filled to at least twice its length; a remark says so. A magnitude spectrum has no
/// phase; the result is meaningless there.
pub fn rephase(data: &mut Dataset, axis: usize, phase0: f64, phase1: f64, pivot: f64) -> Result<()> {
    if ![phase0, phase1, pivot].iter().all(|v| v.is_finite()) {
        return Err(Error::Setting("the phase is not a number".into()));
    }
    if data.axes.iter().any(|a| a.domain != Domain::Frequency) {
        return Err(Error::NotFrequency);
    }
    if !data.is_consistent() || data.block.re.is_empty() {
        return Err(Error::Inconsistent);
    }
    let count = data.axes.len();
    let size = data.axes.get(axis).ok_or(Error::Dimensions(count))?.size;
    let turn = rotation(size, phase0, phase1, pivot, 0.0);
    let from_real = "The imaginary part was computed from the real part.";
    let add_remark = |remarks: &mut Vec<String>| {
        if !remarks.iter().any(|r| r == from_real) {
            remarks.push(from_real.into());
        }
    };
    match (count, axis) {
        (1, 0) => {
            let im = match data.block.im.take() {
                Some(im) => im,
                None => {
                    add_remark(&mut data.remarks);
                    imaginary(&data.block.re)
                }
            };
            let (re, im) = turned(&data.block.re, &im, &turn);
            data.block.re = re;
            data.block.im = Some(im);
        }
        (2, 1) => match &mut data.block.im {
            Some(im) => data.block.re.par_chunks_mut(size).zip(im.par_chunks_mut(size)).for_each(|(row, im)| {
                let (re, new) = turned(row, im, &turn);
                row.copy_from_slice(&re);
                im.copy_from_slice(&new);
            }),
            None => {
                add_remark(&mut data.remarks);
                data.block.re.par_chunks_mut(size).for_each(|row| {
                    let (re, _) = turned(row, &imaginary(row), &turn);
                    row.copy_from_slice(&re);
                });
            }
        },
        (2, 0) => {
            add_remark(&mut data.remarks);
            data.block.im = None;
            let n2 = data.axes[1].size;
            let re = &data.block.re;
            let columns: Vec<Vec<f64>> = (0..n2)
                .into_par_iter()
                .map(|j| {
                    let column: Vec<f64> = re[j..].iter().step_by(n2).copied().collect();
                    turned(&column, &imaginary(&column), &turn).0
                })
                .collect();
            data.block.re.par_chunks_mut(n2).enumerate().for_each(|(i, row)| {
                row.iter_mut().zip(&columns).for_each(|(v, c)| *v = c[i]);
            });
        }
        _ => return Err(Error::Dimensions(count)),
    }
    Ok(())
}

/// `re + i im` has the sign of Bruker files, which is the conjugate of what the transform here gives.
fn turned(re: &[f64], im: &[f64], turn: &[C64]) -> (Vec<f64>, Vec<f64>) {
    re.iter()
        .zip(im)
        .zip(turn)
        .map(|((r, i), t)| {
            let z = C64::new(finite(*r), -finite(*i)) * t;
            (z.re, -z.im)
        })
        .unzip()
}

/// Imaginary part (Bruker sign) that belongs to a real part: a signal does not begin before it is excited.
pub fn imaginary(re: &[f64]) -> Vec<f64> {
    let n = re.len();
    if n < 2 {
        return vec![0.0; n];
    }
    let mut planner = FftPlanner::new();
    let mut z: Vec<C64> = re.iter().map(|v| C64::new(finite(*v), 0.0)).collect();
    planner.plan_fft_forward(n).process(&mut z);
    for (k, v) in z.iter_mut().enumerate() {
        *v *= match (2 * k).cmp(&n) {
            std::cmp::Ordering::Less if k > 0 => 2.0,
            std::cmp::Ordering::Greater => 0.0,
            _ => 1.0,
        };
    }
    planner.plan_fft_inverse(n).process(&mut z);
    z.iter().map(|v| -v.im / n as f64).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{DimRecipe, Recipe, process};
    use spectro_io::{Axis, Block, Experiment, Unit};

    fn spectrum(phase0: f64, phase1: f64) -> Dataset {
        let n = 512;
        let (re, im) = (0..n)
            .map(|k| {
                let t = k as f64;
                let z = C64::from_polar((-t / 60.0).exp(), 0.7 * t) + C64::from_polar((-t / 90.0).exp(), -1.3 * t);
                (z.re, z.im)
            })
            .unzip();
        let axis = Axis::new(n, Domain::Time, Unit::Seconds, 0.0, 1e-3);
        let raw = Dataset::new(vec![axis], Block::complex(re, im), Experiment::unknown());
        process(&raw, &Recipe { dims: vec![DimRecipe { phase0, phase1, ..DimRecipe::default() }], ..Recipe::default() })
            .unwrap()
    }

    fn difference(a: &[f64], b: &[f64]) -> f64 {
        let size = b.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        a.iter().zip(b).fold(0.0f64, |m, (a, b)| m.max((a - b).abs())) / size
    }

    #[test]
    fn turning_later_is_the_same_as_turning_at_once() {
        let wanted = spectrum(35.0, -90.0);
        let mut with = spectrum(0.0, 0.0);
        let mut without = with.clone();
        without.block.im = None;
        rephase(&mut with, 0, 35.0, -90.0, 0.0).unwrap();
        rephase(&mut without, 0, 35.0, -90.0, 0.0).unwrap();
        assert!(difference(&with.block.re, &wanted.block.re) < 1e-12);
        assert!(difference(with.block.im.as_ref().unwrap(), wanted.block.im.as_ref().unwrap()) < 1e-12);
        // the signal was zero-filled to twice its length, so nothing is lost without the imaginary part
        assert!(difference(&without.block.re, &wanted.block.re) < 1e-9);
        assert!(with.remarks.is_empty() && without.remarks.len() == 1);
    }

    #[test]
    fn both_axes_of_a_matrix() {
        let line = spectrum(0.0, 0.0);
        let turned_line = spectrum(20.0, 0.0);
        let n = line.block.re.len();
        let axis = |size| Axis::new(size, Domain::Frequency, Unit::Ppm, 9.0, -0.01);
        // the line along one dimension, three equal copies along the other
        let along2: Vec<f64> = (0..3).flat_map(|_| line.block.re.clone()).collect();
        let mut d = Dataset::new(vec![axis(3), axis(n)], Block::real(along2), Experiment::unknown());
        rephase(&mut d, 1, 20.0, 0.0, 0.0).unwrap();
        assert!(difference(&d.block.re[n..2 * n], &turned_line.block.re) < 1e-9);
        let along1: Vec<f64> = line.block.re.iter().flat_map(|v| [*v; 3]).collect();
        let mut d = Dataset::new(vec![axis(n), axis(3)], Block::real(along1), Experiment::unknown());
        rephase(&mut d, 0, 20.0, 0.0, 0.0).unwrap();
        let second: Vec<f64> = d.block.re[1..].iter().step_by(3).copied().collect();
        assert!(difference(&second, &turned_line.block.re) < 1e-9);
    }

    #[test]
    fn calibration_moves_the_axis() {
        let mut d = spectrum(0.0, 0.0);
        let before = d.axes[0].value(100.0);
        assert_eq!(calibrate(&mut d, 0, 7.30, 7.26).unwrap(), 7.26 - 7.30);
        assert!((d.axes[0].value(100.0) - before + 0.04).abs() < 1e-12);
        assert!(shift(&mut d, 1, 0.1).is_err() && shift(&mut d, 0, f64::NAN).is_err());
    }
}
