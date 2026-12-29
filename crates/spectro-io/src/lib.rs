//! Readers for spectroscopic data files.
//!
//! The crate turns folders, ZIP archives and single files into [`Dataset`] values with physical axes. It never
//! writes to a source, never follows a path out of it and bounds the memory any file can claim ([`Limits`]).
//!
//! The usual way in is [`scan`](fn@scan), which lists what a source contains, followed by [`read`] for one of the finds.
//!
//! - Every format has a module in [`formats`]; its documentation says what is supported and on what evidence.
//! - All formats deliver the same conventions for signs, sense of rotation and order of rows, described at [`Block`] and
//!   [`Encoding2D`]. A transform needs to know nothing about the vendor.
//! - What a spectrum shows is concluded from pulse sequence and nuclei ([`classify`]), and the basis is part of the result.
//! - Whatever was missing, contradictory or repaired is said in [`Dataset::remarks`]. A file that cannot be read yields an
//!   [`Error`] that names the file and the cause.
//!
//! `tools/verify/compare_readers.py` compares the results with independent readers and with the vendor's own spectra.
//!
//! ```no_run
//! # fn main() -> Result<(), spectro_io::Error> {
//! let source = spectro_io::source::open("path/to/folder-or-file".as_ref())?;
//! for find in spectro_io::scan(source.as_ref()).finds {
//!     let data = spectro_io::read(source.as_ref(), &find)?;
//!     println!("{} {:?} {:?}", find.path, data.experiment.kind, data.shape());
//! }
//! # Ok(())
//! # }
//! ```

pub mod bytes;
pub mod classify;
pub mod data;
pub mod error;
pub mod experiment;
pub mod formats;
pub mod scan;
pub mod source;

pub use data::{Axis, Block, Dataset, Domain, Encoding2D, Quantity, Sampling, Unit, Vertical};
pub use error::{Error, ErrorKind, Result};
pub use experiment::{Experiment, ExperimentKind};
pub use scan::{Find, FindStatus, Format, Scan, read, scan};
pub use source::{Limits, Source};
