//! Known compounds with similar 13C shifts.
//!
//! Compares a list of signals with the reference database of [AILSA](https://github.com/steinbeck/ailsa), an SQLite file
//! with the natural products of COCONUT (predicted shifts) and the compounds of nmrshiftdb2 (measured shifts). The
//! comparison and the order of the results are those of `ailsa dereplicate` (MIT), see [`compare`].
//!
//! This crate stands apart on purpose: neither the engines nor the AI depend on it. Looking up what is known is not
//! elucidation.

pub mod compare;
mod database;
mod formula;
mod index;
mod signals;

pub use compare::{Signal, Tolerance};
pub use database::{Contents, Database, Found, Hit, Line, Query, Reference, Source};
pub use formula::Formula;
pub use index::build as build_index;
pub use signals::{Reading, read};

#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// Not the database, or a damaged one.
    #[error("this is not the reference database ({0})")]
    NotTheDatabase(String),
    #[error("the file with the list of all shifts is missing or damaged ({0})")]
    Index(String),
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
