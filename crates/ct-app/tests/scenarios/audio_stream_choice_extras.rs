//! Additional real chooser surfaces and ownership checks; no speech inference.
use super::*;
use crate::{failure_artifacts::FailureArtifacts, p4_stream_mux as joint};
use ct_app::transcription_review as review;
use ct_model::{ClipId, ClipSource, Project, Time};
use egui::{FontId, Rect, accesskit::Role, epaint::Shape};

#[path = "audio_stream_choice_extras/support.rs"]
mod support;
use support::*;
#[path = "audio_stream_choice_extras/lifecycle.rs"]
mod lifecycle;
#[path = "audio_stream_choice_extras/surfaces.rs"]
mod surfaces;

pub fn generate_keyboard() {
    surfaces::generate_keyboard();
}
pub fn narrow_titles() {
    surfaces::narrow_titles();
}
pub fn stale_popup() {
    lifecycle::stale_popup();
}
pub fn locked_and_long() {
    lifecycle::locked_and_long();
}
