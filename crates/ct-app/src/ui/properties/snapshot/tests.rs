use super::*;
use crate::{document::Document, scoped_editor::ScopedEditor, settings::Settings};
use ct_model::{ClipMarker, ClipSource, Group, MarkerId, Project, Time, Timeline};
use egui::Context;

mod fixture;
mod freshness;
mod owners;
mod retirement;

mod actions;
