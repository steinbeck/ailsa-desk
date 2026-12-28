//! The common form every reader produces.

use crate::experiment::Experiment;
use serde::{Deserialize, Serialize};

/// Whether a dimension holds a signal over time or a spectrum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Time,
    Frequency,
}

/// Unit of an axis as shown to people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Ppm,
    Hertz,
    Seconds,
    /// Wavenumber, 1/cm.
    PerCentimetre,
    Nanometre,
    /// Mass-to-charge ratio.
    MassToCharge,
    Points,
}

/// How the indirect dimension of raw 2D data encodes sign discrimination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding2D {
    /// No quadrature: magnitude spectra.
    Qf,
    Qsec,
    Tppi,
    States,
    StatesTppi,
    EchoAntiecho,
}

/// One dimension. `values[i] = first + i * step` in `unit`; NMR axes usually have a negative step.
///
/// In the time domain `size` counts what is stored: complex points in the direct dimension if the block has an imaginary
/// part, otherwise real ones; rows in the indirect dimension. `step` is the time from one of them to the next. With
/// [`Encoding2D::States`], [`Encoding2D::StatesTppi`] and [`Encoding2D::EchoAntiecho`] two consecutive rows belong to the
/// same evolution time, so rows `2k` and `2k + 1` were taken at `2k * step`, and `2 * step` is one over the spectral width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    pub size: usize,
    pub domain: Domain,
    pub unit: Unit,
    pub first: f64,
    pub step: f64,
    /// `1H`, `13C`, ... for NMR.
    pub nucleus: Option<String>,
    /// Frequency in MHz that converts Hz to ppm on this axis (Bruker SF; the reference frequency at 0 ppm).
    pub reference_mhz: Option<f64>,
    /// Spectral width in Hz.
    pub width_hz: Option<f64>,
    /// Shift in ppm at the centre of the raw spectral width, needed to place an own transform.
    pub centre_ppm: Option<f64>,
    /// Points the receiver filter delays the signal by (Bruker GRPDLY, JEOL digital filter); time domain only.
    pub group_delay: Option<f64>,
    pub encoding: Option<Encoding2D>,
}

impl Axis {
    pub fn value(&self, index: f64) -> f64 {
        self.first + index * self.step
    }

    pub fn index(&self, value: f64) -> f64 {
        (value - self.first) / self.step
    }
}

/// Numbers in row-major order; the last axis is the directly detected one and varies fastest.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub re: Vec<f64>,
    /// Imaginary part of the direct dimension, same length as `re`, if the file has one.
    pub im: Option<Vec<f64>>,
}

/// One spectrum, FID or 2D matrix with everything needed to show and process it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    /// Slowest dimension first: 1D `[f2]`, 2D `[f1, f2]`.
    pub axes: Vec<Axis>,
    pub block: Block,
    pub experiment: Experiment,
    /// Remarks a person should see (checksum mismatch tolerated, axis guessed, points missing).
    pub remarks: Vec<String>,
    /// For irregular axes (mass spectra as peak lists): the x values themselves.
    pub x: Option<Vec<f64>>,
}

impl Dataset {
    pub fn shape(&self) -> Vec<usize> {
        self.axes.iter().map(|a| a.size).collect()
    }

    pub fn dimensions(&self) -> usize {
        self.axes.len()
    }

    /// True if the number of values matches the axes and no axis is degenerate.
    pub fn is_consistent(&self) -> bool {
        let points: usize = self.axes.iter().map(|a| a.size).product();
        points == self.block.re.len()
            && self.block.im.as_ref().is_none_or(|im| im.len() == points)
            && self.x.as_ref().is_none_or(|x| x.len() == points)
            && self.axes.iter().all(|a| a.first.is_finite() && a.step.is_finite() && a.step != 0.0)
    }
}
