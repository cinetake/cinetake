//! Held range gestures cannot outlive their document, scope or selected range.
//! Generated color-only projects; no source files, devices or native playback.
use super::*;
use ct_app::document::Document;
use ct_model::{Clip, ClipId, ClipSource, Project, Time};
use egui::accesskit::Role;

#[path = "range_handles_lifecycle/groups.rs"]
mod groups;
#[path = "range_handles_lifecycle/owners.rs"]
mod owners;
#[path = "range_handles_lifecycle/support.rs"]
mod support;

pub use groups::flow as groups_flow;
pub use owners::{flow as owners_flow, release_flow};
use support::*;

#[path = "range_handles_lifecycle/fullscreen.rs"]
mod fullscreen;
pub use fullscreen::flow as fullscreen_flow;
