//! Surface-isolated demand and preserved relationship presentation.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, Project, Timeline};
use egui::{FontId, epaint::Shape};

#[path = "visibility/geometry.rs"]
mod geometry;
#[path = "visibility/heading.rs"]
mod heading;
#[path = "visibility/hidden_editor.rs"]
mod hidden_editor;
#[path = "visibility/names.rs"]
mod names;
#[path = "visibility/partner.rs"]
mod partner;
#[path = "visibility/support.rs"]
mod support;
use support::*;

pub fn heading_only() {
    heading::run();
}
pub fn displayed_names_only() {
    names::run();
}
pub fn label_geometry() {
    geometry::run();
}
pub fn locked_partner() {
    partner::run();
}

pub fn clipped_editor() {
    hidden_editor::run();
}
