//! Readers for spectroscopic data files.
//!
//! The crate turns folders, ZIP archives and single files into [`Dataset`] values with physical axes. It never
//! writes to a source, never follows a path out of it and bounds the memory any file can claim ([`Limits`]).
//!
//! The usual way in is [`scan`], which lists what a source contains, followed by [`read`] for one of the finds.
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

pub use data::{Axis, Block, Dataset, Domain, Encoding2D, Sampling, Unit};
pub use error::{Error, ErrorKind, Result};
pub use experiment::{Experiment, ExperimentKind};
pub use scan::{Find, FindStatus, Format, Scan, read, scan};
pub use source::{Limits, Source};
