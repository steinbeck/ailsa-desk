//! Processing and measuring NMR spectra.
//!
//! Everything works on [`spectro_io::Dataset`] and depends on nothing else of the program, so the crate can be used on
//! its own. Four groups of functions:
//!
//! - **From signal to spectrum:** [`process()`] with a [`Recipe`], [`Unphased`] for turning phases without a new
//!   transform, [`autophase`], [`baseline`], [`reference`].
//! - **Measuring:** [`noise`], [`resolution`], [`peaks`] in 1D, [`cross_peaks`] in 2D (free and at known positions),
//!   [`slices`], [`integrals`], [`multiplets`].
//! - **Drawing:** [`view`] (min/max per screen column, pyramid), [`contours`].
//! - **Settings:** [`recipe`] uses the names of the app, so its settings can be passed on unchanged.
//!
//! What the functions find is a measurement, not a decision: a peak that looks like a satellite, a foot of a large line
//! or a t1 streak carries a [`peaks::Hint`] or [`cross_peaks::CrossHint`] and stays in the list.
//!
//! # Conventions of raw data
//!
//! Raw data are expected as the spectrometer wrote them; nothing is rotated or re-ordered by the reader.
//!
//! - Direct dimension with `im`: complex points, a positive frequency of `re + i im` lies at higher ppm.
//! - Direct dimension without `im`: real points taken one after the other at twice the rate. `encoding` tells which:
//!   [`Qsec`](spectro_io::Encoding2D::Qsec) as Bruker stores `AQ_mod qseq` (signs `+ + - -` still to be applied), anything else as TPPI.
//! - Indirect dimension: one row per recorded signal; `encoding` tells how rows belong together. The direction and the
//!   rotation of each kind were determined against processed spectra of the vendor, see `docs/dev/processing.md`.
//! - Phases follow Bruker: `phase0 + phase1 * (position - pivot)`, position 0 at the high-ppm edge. With `pivot` 0
//!   the numbers `PHC0` and `PHC1` of a Bruker data set can be used directly.

pub mod autophase;
pub mod baseline;
pub mod contours;
pub mod cross_peaks;
pub mod error;
pub mod integrals;
mod linalg;
pub mod multiplets;
pub mod noise;
pub mod peaks;
mod phasing;
pub mod process;
pub mod recipe;
pub mod reference;
pub mod resolution;
pub mod slices;
mod stats;
mod transform;
pub mod view;
pub mod window;

pub use error::{Error, Result};
pub use process::{Unphased, process};
pub use recipe::{Baseline, DimRecipe, Recipe, Window};
