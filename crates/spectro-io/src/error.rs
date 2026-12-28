//! Errors a person can understand: what is wrong, where, and in which part of which file.

use serde::{Deserialize, Serialize};

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Why a file could not be read. The kind is stable and meant for programs; the message is for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The file or folder is not there or may not be opened.
    NotAccessible,
    /// The file ends before the data its header promises.
    Truncated,
    /// The content contradicts itself or the format.
    Malformed,
    /// A valid file of a kind or variant this crate does not read.
    Unsupported,
    /// Reading would need more memory than [`crate::Limits`] allows.
    TooLarge,
    /// A checksum in the file does not match its data.
    Checksum,
    /// The archive tries to reach outside itself or expands beyond all measure.
    Hostile,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize, Deserialize)]
#[error("{path}: {message}")]
pub struct Error {
    pub kind: ErrorKind,
    /// Path inside the source, never an absolute path of the computer.
    pub path: String,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self { kind, path: path.into(), message: message.into() }
    }

    pub fn malformed(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Malformed, path, message)
    }

    pub fn truncated(path: impl Into<String>, expected: u64, found: u64) -> Self {
        Self::new(ErrorKind::Truncated, path, format!("the file ends early: {expected} bytes expected, {found} found"))
    }

    pub fn unsupported(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unsupported, path, message)
    }
}
