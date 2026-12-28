//! LSD (Logic for Structure Determination) by Jean-Marc Nuzillard, driven as a separate program.
//!
//! The syntax follows the LSD manual; observed behaviour is collected in `docs/dev/lsd-behaviour.md`.

mod input;
mod output;
mod run;
mod split;

pub use crate::engine::{Input, Line};
pub use input::write;
pub use output::{Report, read_report, read_solutions};
pub use run::Lsd;
