//! Project model, command layer and journal of Ailsa-Desk.
//!
//! See `docs/PLAN.md`, section 2.1. A [`command::Command`] is carried out in a [`state::Transaction`]; the committed
//! changes form the [`journal::Journal`], from which state, undo, playback and the record follow.

mod carve;
pub mod command;
pub mod desk;
pub mod exec;
pub mod guard;
pub mod journal;
pub mod mend;
pub mod model;
pub mod problem_of;
pub mod refs;
mod removed;
pub mod state;
pub mod store;
pub mod text;
