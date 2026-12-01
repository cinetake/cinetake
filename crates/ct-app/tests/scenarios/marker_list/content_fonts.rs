//! Isolated visible marker text; optional system fonts are never primed in this UI.
use super::*;

#[path = "content_fonts/checks.rs"]
mod checks;
#[path = "content_fonts/editor.rs"]
mod editor;
#[path = "content_fonts/tooltips.rs"]
mod tooltips;
use checks::*;

#[path = "content_fonts/visibility.rs"]
mod visibility;

pub(super) fn hidden_later_line() {
    visibility::later_line();
}
pub(super) fn hidden_collapsed_properties() {
    visibility::collapsed_properties();
}
pub(super) fn hidden_overscan() {
    visibility::clipped_overscan();
}
pub(super) fn hidden_editor() {
    visibility::clipped_editor();
}

const CJK: &str = "日本語";

#[path = "content_fonts/disabled.rs"]
mod disabled;

pub(super) fn disabled_editor() {
    disabled::run();
}

pub(super) fn window_row() {
    host_fonts();
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    rename(&mut h, &fixture.address(0), Time::from_seconds(10.0), CJK);
    h.remove_cursor();
    assert_unloaded(&h, "fixture before Marker window opens");
    ct_app::ui::markers::open(app(&mut h));
    assert!(app(&mut h).state.markers.selected.is_none());
    let before = Snapshot::take(&mut h);
    settle(&mut h);
    let label = fixture.row_label(&mut h, &fixture.address(0));
    let rect = painted_row(&h, &label).expect("actual CJK Marker-window row is painted");
    assert!(rect.is_positive() && h.ctx.viewport_rect().contains_rect(rect));
    assert!(
        app(&mut h).state.markers.selected.is_none(),
        "no label editor can prime fonts"
    );
    before.assert_same(&mut h);
    glyphs(&h, "visible Marker-window row");
    screenshot(&mut h, "phase13-marker-content-font-window-en");
}

pub(super) fn properties_row() {
    host_fonts();
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    rename(&mut h, &fixture.address(0), Time::from_seconds(10.0), CJK);
    assert_unloaded(&h, "fixture before Properties opens");
    h.set_size(egui::vec2(1440.0, 1800.0));
    app(&mut h).state.selection = vec![fixture.clip];
    app(&mut h).settings.show_properties = true;
    h.remove_cursor();
    let before = Snapshot::take(&mut h);
    settle(&mut h);
    let label = format!(
        "{}  {CJK}",
        Time::from_seconds(10.0).timecode(app(&mut h).frame_rate())
    );
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    settle(&mut h);
    let rect = painted_row(&h, &label).expect("actual CJK Properties marker row is painted");
    assert!(rect.is_positive() && h.ctx.viewport_rect().contains_rect(rect));
    assert!(
        !app(&mut h).state.markers.open,
        "the Marker window is not an alternate font trigger"
    );
    assert!(app(&mut h).state.markers.selected.is_none());
    assert_eq!(app(&mut h).state.selection, vec![fixture.clip]);
    before.assert_same(&mut h);
    glyphs(&h, "visible Properties marker row");
    screenshot(&mut h, "phase13-marker-content-font-properties-en");
}

pub(super) fn first_input() {
    editor::run(false);
}

pub(super) fn first_paste() {
    editor::run(true);
}

pub(super) fn visible_tooltips() {
    tooltips::run(false);
}

pub(super) fn clip_tooltip() {
    tooltips::run(true);
}

#[path = "content_fonts/localized.rs"]
mod localized;

pub(super) fn localized_inputs() {
    localized::first_inputs();
}
pub(super) fn localized_presentation() {
    localized::rows_and_tooltips();
}
