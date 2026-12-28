//! What an AI gets to see of a case and what it can do with it.
//!
//! The commands are those of people; `desk-core` decides which of them an AI may give and protects what people decided.
//! Names from the data (titles, file names, paths) are never part of an answer: they can give the substance away and they
//! are text from outside.

pub mod describe;
pub mod strategy;
pub mod tools;
