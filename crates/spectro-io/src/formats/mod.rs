//! One module per file format.
//!
//! Every module offers the same two functions and is entered in the table in `scan.rs`:
//!
//! ```ignore
//! /// Everything of this format in the source. Never fails: damaged data are reported as `FindStatus::Damaged`.
//! pub fn scan(source: &dyn Source) -> Vec<Find>;
//! /// Reads one of the finds listed by `scan` completely.
//! pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset>;
//! ```
//!
//! Rules for readers:
//!
//! - `Find::path` is the file, or the folder that holds all files of the measurement; the root of the source is the empty
//!   path. Files at or below it count as recognised.
//! - Headers are claims, not facts. Sizes are checked against the actual length of the file and against
//!   [`crate::Limits`] ([`crate::bytes::check_points`]) before memory is allocated; arithmetic on them is checked or
//!   saturating; nothing is indexed without a check.
//! - What was guessed, repaired or left out goes into `Dataset::remarks`, in words a chemist understands.
//! - The kind of experiment comes from pulse sequence and nuclei ([`crate::classify`]), never from the title.
//! - Sample data go to `tests/data/<format>/<name>/` with a `SOURCE.md`; `tests/damaged.rs` then feeds damaged versions of
//!   them to the reader without further code.

pub mod bruker;
pub mod jcamp;
pub mod jeol;
pub mod mzml;
pub mod nmredata;
pub mod nmrml;
pub mod nmrpipe;
mod pairs;
mod quadrants;
mod rotation;
pub mod varian;
pub mod vendor;
