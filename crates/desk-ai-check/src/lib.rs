//! Stand-ins for everything an AI run talks to, so that every ending can be produced on purpose, without an account,
//! without cost and without a network.
//!
//! [`service::Service`] is a service with the interfaces of the Claude API and of OpenAI. [`stage::Stage`] is the app: a
//! few tools, news, and ears for events and transcript. The program `fake-claude` stands in for Claude Code.

// This crate exists for tests only; a stand-in that cannot start should fail loudly.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod client;
pub mod service;
pub mod stage;
