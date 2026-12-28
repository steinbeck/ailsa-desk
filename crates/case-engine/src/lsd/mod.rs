//! LSD (Logic for Structure Determination) by Jean-Marc Nuzillard, driven as a separate program.
//!
//! The syntax follows the LSD manual; observed behaviour is collected in `docs/dev/lsd-behaviour.md`.

mod input;
mod output;

pub use input::{Input, Line, write};
pub use output::{Report, read_report, read_solutions};
