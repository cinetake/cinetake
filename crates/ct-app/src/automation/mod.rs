//! Local automation's typed core. Transport, authentication and UI opt-in are
//! integrated separately; merely importing this module starts nothing.
pub mod commands;
pub(crate) mod edits;
mod files;
pub(super) mod focused_scope;
mod input_grants;
mod inputs;
pub mod mcp;
pub(super) mod media_placement;
pub mod panel;
pub mod protocol;
#[cfg(windows)]
pub(crate) mod recording;
mod runtime;
pub mod session;
pub mod transport;
pub use runtime::*;
#[cfg(all(test, windows))]
pub(crate) mod app_tests;
