//! The app's tools over the Model Context Protocol.
//!
//! ```text
//! Claude Code, Claude Desktop, …  ⇄  ailsa-desk-core mcp  ⇄  the running app
//!            MCP on standard in- and output        [`talk`] on a local socket
//! ```
//!
//! The protocol lives in the small program in the middle (`bridge`), so that the app can be started and closed while a
//! client stays connected. The app side is [`Front`]. It knows two kinds of guests: a run it started itself, which has
//! a pass, and a visitor, whom the user has to admit.

mod bridge;
mod front;
mod server;
mod socket;
mod talk;

pub use bridge::bridge;
pub use front::{Decision, Front, Pass, Reception};
pub use talk::Client;

/// Tells the bridge where the app listens. Without it, the bridge looks into the data folder.
pub const ADDRESS_VARIABLE: &str = "AILSA_DESK_SOCKET";
/// Tells the bridge the pass of a run.
pub const PASS_VARIABLE: &str = "AILSA_DESK_PASS";
