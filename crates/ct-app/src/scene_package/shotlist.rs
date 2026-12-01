//! Explicit metadata-only shotlist admission and session-only guidance.
mod archive;
mod controller;
mod guide;
mod manifest;
mod panel;
mod report;
mod transfer;

pub use controller::{Review, can_open, open, open_path, selection_changed, update};
pub(super) use guide::display_text;
pub use panel::show_window;
pub(super) use transfer::{
    Snapshot, selected_snapshot, snapshot_available, validate_snapshot, validate_update,
};

#[cfg(all(test, windows))]
pub(super) use transfer::choose_package_for_test;
