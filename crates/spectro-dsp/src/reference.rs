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
/// Uses the imaginary part of the data for 1D spectra that have one. Otherwise it is computed from the real part, which is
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
        (2, 1) => {
            add_remark(&mut data.remarks);
            data.block.im = None;
            data.block.re.par_chunks_mut(size).for_each(|row| {
                let (re, _) = turned(row, &imaginary(row), &turn);
                row.copy_from_slice(&re);
            });
        }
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
