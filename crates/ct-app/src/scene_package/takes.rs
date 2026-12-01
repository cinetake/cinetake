//! Private guided take-session workflow.
mod admission;
#[cfg(windows)]
mod controller;
mod input;
mod jobs;
mod package;
mod panel;
#[cfg(windows)]
mod recovery;
mod render;
mod session;
mod workspace;
#[cfg(windows)]
pub use controller::{Review, can_open, open, selection_changed, show_window, update};
#[cfg(windows)]
pub(crate) use controller::{
    defer_managed_import, recording_defaults, recording_output, recording_take, setup_dialog,
    take_starter,
};
#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use unsupported::*;

#[cfg(windows)]
pub(crate) use controller::saving_owned_workspace;
