//! Localized visible controls; every first-input route owns a fresh context.
use super::*;
#[path = "localized/editing.rs"]
mod editing;
#[path = "localized/presentation.rs"]
mod presentation;
#[path = "localized/support.rs"]
mod support;
use support::*;

pub(super) fn first_inputs() {
    editing::run();
}
pub(super) fn rows_and_tooltips() {
    presentation::run();
}
