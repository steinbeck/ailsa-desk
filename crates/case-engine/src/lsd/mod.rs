//! LSD (Logic for Structure Determination) by Jean-Marc Nuzillard, driven as a separate program.
//!
//! The syntax follows the LSD manual; observed behaviour is collected in `docs/dev/lsd-behaviour.md`.

mod by_hand;
mod fragment;
mod input;
mod output;
mod run;
mod split;

pub use crate::engine::{Input, Line};
pub use by_hand::{ByHand, ByHandError, Reach, reaches};
pub use fragment::read_fragment;
pub use input::write;
pub use output::{Report, blamed, read_report, read_solutions};
pub use run::Lsd;
