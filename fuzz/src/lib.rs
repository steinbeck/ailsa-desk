//! What is fuzzed, one function per target. The programs in `fuzz_targets` call them with what libFuzzer thinks up, and
//! `tests/corpus.rs` with everything it has found worth keeping.

mod app;
mod readers;

pub use app::{frames, project, requests};
pub use readers::{archive, bruker, jcamp, jeol, mzml, nmredata, nmrml, nmrpipe, varian, vendor};

pub type Target = fn(&[u8]);

/// Every target under the name of its program and its corpus.
pub const TARGETS: &[(&str, Target)] = &[
    ("archive", archive),
    ("bruker", bruker),
    ("frames", frames),
    ("jcamp", jcamp),
    ("jeol", jeol),
    ("mzml", mzml),
    ("nmredata", nmredata),
    ("nmrml", nmrml),
    ("nmrpipe", nmrpipe),
    ("project", project),
    ("requests", requests),
    ("varian", varian),
    ("vendor", vendor),
];
