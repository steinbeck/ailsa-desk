//! AI for Ailsa-Desk: one way to run an AI, several services behind it, and the app's tools for clients from outside.
//!
//! - [`tools`]: the trait the app implements. An AI can do what these tools do and nothing else.
//! - [`conductor`]: a run from start to its one end, the same for every service: pause, question, taking over, limits,
//!   news of what the user changed, transcript, continuing after a restart.
//! - [`provider`]: Claude Code as installed by the user, the Claude API, and services with the interface of OpenAI.
//! - [`mcp`]: the same tools over the Model Context Protocol, for Claude Code and for programs from outside.
//! - [`secret`]: keys, only in the key store of the operating system.

pub mod conductor;
pub mod event;
mod folder;
mod link;
pub mod mcp;
pub mod prices;
pub mod provider;
pub mod secret;
mod sse;
pub mod stop;
pub mod tools;
pub mod transcript;

pub use conductor::{Engine, Host, Plan, Run};
pub use event::{CostBasis, PlanUse, RunEvent};
pub use link::Link;
pub use provider::Provider;
pub use secret::{KeyStore, Secret, SystemKeys};
pub use stop::{Limit, StopCause};
pub use tools::{Call, Cancel, Nature, Png, ToolOutput, ToolSpec, Tools, Verdict};
pub use transcript::Past;
