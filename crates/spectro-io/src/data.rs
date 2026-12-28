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
    /// Number of a single spectrum in a series, from 1: different delays, gradients or times, not a second frequency.
    Rows,
}

/// How the indirect dimension of raw 2D data encodes sign discrimination.
///
/// The variants also fix the order and the sense of the rows. `ν` is the distance of a signal from the centre of the
/// indirect dimension in Hz, positive towards higher shift, `t1` the evolution time of an increment and `k` its number.
/// Readers of formats with another order or sense exchange, negate or conjugate rows, so that every consumer can rely on
/// this. (Established by transforming raw data of ten laboratories and comparing with the vendor's spectra.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding2D {
    /// No quadrature, for magnitude spectra. One row per increment, modulated with `exp(-2πi ν t1)`.
    Qf,
    /// Sequential quadrature: rows alternate between cosine and sine, each half an increment later than the one before.
    Qsec,
    /// One row per half increment, modulated with a cosine of the frequency `SW/2 - ν`: zero is the highest shift.
    Tppi,
    /// Row `2k` is modulated with `cos(2π ν t1)`, row `2k + 1` with `sin(2π ν t1)`.
    States,
    /// Like [`Encoding2D::States`], with both rows multiplied by `(-1)^k`.
    StatesTppi,
    /// Row `2k` is modulated with `exp(-2πi ν t1)`, row `2k + 1` with `exp(+2πi ν t1)`.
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
    /// Of the indirect dimension of raw data. On the direct dimension it is set only for data without imaginary part:
    /// [`Encoding2D::Qsec`] for sequential quadrature, [`Encoding2D::Qf`] for a single detector, which cannot tell the
    /// two sides of the centre apart, [`Encoding2D::Tppi`] if the signs are already changed as [`Block`] describes.
    pub encoding: Option<Encoding2D>,
    /// Which increments of the indirect dimension were recorded, if not all of them.
    pub sampling: Option<Sampling>,
}

/// Non-uniform sampling of an indirect dimension. The rows are stored in the order of recording, not sorted by time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sampling {
    /// Number of increments of the complete grid. An increment is one evolution time: two rows with
    /// [`Encoding2D::States`], [`Encoding2D::StatesTppi`] and [`Encoding2D::EchoAntiecho`], otherwise one.
    pub grid: usize,
    /// Position on that grid of each recorded increment, counted from 0, all of them below `grid`.
    pub positions: Vec<usize>,
}

impl Axis {
    /// An axis with everything optional left open.
    pub fn new(size: usize, domain: Domain, unit: Unit, first: f64, step: f64) -> Self {
        Self {
            size,
            domain,
            unit,
            first,
            step,
            nucleus: None,
            reference_mhz: None,
            width_hz: None,
            centre_ppm: None,
            group_delay: None,
            encoding: None,
            sampling: None,
        }
    }

    /// The slow dimension of a series of single spectra, or of increments that are not to be transformed.
    pub fn rows(size: usize) -> Self {
        Self::new(size, Domain::Time, Unit::Rows, 1.0, 1.0)
    }

    pub fn value(&self, index: f64) -> f64 {
        self.first + index * self.step
    }

    pub fn index(&self, value: f64) -> f64 {
        (value - self.first) / self.step
    }
}

/// Numbers in row-major order; the last axis is the directly detected one and varies fastest.
///
/// Signs are the same for all formats; readers negate the imaginary part where a format has the opposite convention:
///
/// - **Time domain, complex.** A signal `ν` Hz from the centre, positive towards higher shift, turns as `exp(+2πi ν t)`.
///   A Fourier transform with `exp(-2πi f t)` therefore finds it at `f = ν`.
/// - **Time domain, without imaginary part.** Sequential quadrature, as on consoles without digital filter: value `2k` is
///   `cos(2π ν t)`, value `2k + 1` is `sin(2π ν t)`, each `step` later than the one before. After changing the sign of
///   values 2 and 3 of every four, a real transform finds the signal at `SW/2 - ν`, as its complex conjugate (which
///   matters for the sense of rotation in the indirect dimension).
/// - **Frequency domain.** The imaginary part is minus the Hilbert transform of the real part along increasing index.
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

impl Block {
    pub fn real(re: Vec<f64>) -> Self {
        Self { re, im: None }
    }

    pub fn complex(re: Vec<f64>, im: Vec<f64>) -> Self {
        Self { re, im: Some(im) }
    }
}

impl Dataset {
    pub fn new(axes: Vec<Axis>, block: Block, experiment: Experiment) -> Self {
        Self { axes, block, experiment, remarks: Vec::new(), x: None }
    }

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
            && self.axes.iter().all(|a| {
                a.first.is_finite()
                    && a.step.is_finite()
                    && a.step != 0.0
                    && a.sampling.as_ref().is_none_or(|s| s.positions.iter().all(|&p| p < s.grid))
            })
    }
}
