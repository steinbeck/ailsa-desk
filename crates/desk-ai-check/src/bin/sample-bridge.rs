//! The bridge of the app as a program of its own, for tests: `sample-bridge <data folder>`.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let data = std::env::args().nth(1).map(PathBuf::from).unwrap_or_default();
    desk_ai::mcp::bridge(&data)
}
