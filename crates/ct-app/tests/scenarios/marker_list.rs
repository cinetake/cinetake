//! Generated marker-window virtualization, real flag reveal and row identity.
use super::*;
use ct_i18n::tr;
use ct_model::{
    Clip, ClipId, ClipSource, Group, MarkerAddress, MarkerId, Project, Speed, Time, Timeline,
};
use egui::{Rect, accesskit::Role};

#[path = "marker_list/fixture.rs"]
mod fixture;
#[path = "marker_list/identity.rs"]
mod identity;
#[path = "marker_list/reveal.rs"]
mod reveal;
#[path = "marker_list/support.rs"]
mod support;
use fixture::*;
use support::*;

pub fn virtualization() {
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 256);
    ct_app::ui::markers::open(app(&mut h));
    h.run_idle();
    let before = Snapshot::take(&mut h);
    let first = fixture.row_label(&mut h, &fixture.root_address());
    assert!(
        painted_row(&h, &first).is_some(),
        "the actual first marker row is visible"
    );
    assert_eq!(app(&mut h).project().timeline.resolved_markers().len(), 258);
    before.assert_same(&mut h);
    let count = row_count(&h);
    assert!(
        (1..=32).contains(&count),
        "the 180-point marker list must create only visible/overscan rows, not {count}"
    );
}

pub fn late_flag_reveal() {
    reveal::run();
}
pub fn stable_row_identity() {
    identity::run();
}

#[path = "marker_list/content_fonts.rs"]
mod content_fonts;

pub fn hidden_fonts_later_line() {
    content_fonts::hidden_later_line();
}
pub fn hidden_fonts_collapsed_properties() {
    content_fonts::hidden_collapsed_properties();
}
pub fn hidden_fonts_overscan() {
    content_fonts::hidden_overscan();
}
pub fn hidden_fonts_editor() {
    content_fonts::hidden_editor();
}

pub fn content_fonts_disabled_editor() {
    content_fonts::disabled_editor();
}

pub fn content_fonts_window() {
    content_fonts::window_row();
}
pub fn content_fonts_properties() {
    content_fonts::properties_row();
}
pub fn content_fonts_editor() {
    content_fonts::first_input();
}
pub fn content_fonts_tooltips() {
    content_fonts::visible_tooltips();
}

pub fn content_fonts_paste() {
    content_fonts::first_paste();
}
pub fn content_fonts_clip_tooltip() {
    content_fonts::clip_tooltip();
}

#[path = "marker_list/edits.rs"]
mod edits;
#[path = "marker_list/narrow.rs"]
mod narrow;

pub fn editing_provenance() {
    edits::run();
}
pub fn narrow_languages() {
    narrow::run();
}

pub fn content_fonts_localized_inputs() {
    content_fonts::localized_inputs();
}
pub fn content_fonts_localized_presentation() {
    content_fonts::localized_presentation();
}

#[path = "marker_list/stored_palette.rs"]
mod stored_palette;
