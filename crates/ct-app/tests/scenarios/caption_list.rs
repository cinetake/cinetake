//! Actual caption list/lane interaction on generated in-memory subtitles.
use super::*;
use ct_app::ui::tools::Tool;
use ct_i18n::tr;
use ct_model::{
    Project, Time,
    captions::{Caption, CaptionFade, CaptionFormat, CaptionId},
};
use egui::{Rect, accesskit::Role};

#[path = "caption_list/support.rs"]
mod support;
use support::*;

pub fn virtualization() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let fixture = Fixture::install(&mut h);
    let before = Snapshot::take(&mut h);
    let first = fixture.row_label(&mut h, 0);
    assert!(
        painted_row(&h, &first).is_some(),
        "the first real row is painted"
    );
    h.get_by_label(&tr("cap-text"));
    fixture.assert_import(&mut h);
    before.assert_same(&mut h);
    let rows = row_count(&h);
    assert!(
        (1..=32).contains(&rows),
        "the 150-point list should build only a viewport plus generous overscan, not {rows} rows"
    );
}

pub fn reveal_and_scroll() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let fixture = Fixture::install(&mut h);
    let before = Snapshot::take(&mut h);
    let late = fixture.row_label(&mut h, TARGET);
    assert!(
        painted_row(&h, &late).is_none(),
        "late row begins outside list viewport"
    );
    focus_lane(&mut h, TARGET);
    let lane = fixture.lane_label(&mut h, TARGET);
    h.get_by_role_and_label(Role::Button, &lane).click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(fixture.ids[TARGET])
    );
    let revealed = painted_row(&h, &late)
        .expect("a real late lane selection must reveal a painted, unclipped list row");
    assert!(revealed.height() > 10.0);
    // The lane does not seek; clicking the revealed list row must really hit it.
    app(&mut h).state.playhead = Time(1);
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &late).click();
    h.run_idle();
    assert_eq!(app(&mut h).state.playhead, start(TARGET));
    before.assert_same(&mut h);
    fixture.assert_import(&mut h);

    let point = painted_row(&h, &late).unwrap().center();
    h.hover_at(point);
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, 600.0),
        modifiers: Modifiers::NONE,
    });
    h.run_idle();
    assert!(
        painted_row(&h, &late).is_none(),
        "manual list scrolling can leave selection"
    );
    assert!(
        any_painted_row(&h),
        "manual scrolling still paints another real cue"
    );
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(fixture.ids[TARGET])
    );
    h.remove_cursor();
    for _ in 0..3 {
        h.step();
    }
    h.run_idle();
    assert!(
        painted_row(&h, &late).is_none(),
        "ordinary repaints must not force selection reveal"
    );
    assert!((1..=32).contains(&row_count(&h)));
    before.assert_same(&mut h);
    fixture.assert_import(&mut h);
}

#[path = "caption_list/gestures.rs"]
mod gestures;
#[path = "caption_list/narrow.rs"]
mod narrow;
#[path = "caption_list/overlap.rs"]
mod overlap;

pub fn narrow_unicode() {
    narrow::run();
}
pub fn gesture_history() {
    gestures::run();
}
pub fn overlap_order() {
    overlap::run();
}

#[path = "caption_list/identity.rs"]
mod identity;
pub fn stable_row_identity() {
    identity::run();
}

#[path = "caption_list/content_fonts.rs"]
mod content_fonts;

pub fn lane_content_fonts() {
    content_fonts::run(content_fonts::Surface::Lane);
}

pub fn list_content_fonts() {
    content_fonts::run(content_fonts::Surface::List);
}

pub fn editor_content_fonts() {
    content_fonts::run(content_fonts::Surface::Editor);
}

#[path = "caption_list/content_edits.rs"]
mod content_edits;

pub fn content_edit_history() {
    content_edits::run();
}

#[path = "caption_list/hidden_fonts.rs"]
mod hidden_fonts;

pub fn overscan_content_fonts() {
    hidden_fonts::overscan();
}

pub fn hidden_editor_content_fonts() {
    hidden_fonts::clipped_editor();
}

pub fn hidden_lane_content_fonts() {
    hidden_fonts::clipped_lane_label();
}
