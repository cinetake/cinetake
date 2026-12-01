//! Hidden marker payload stays lazy until the same content is actually presented.
use super::*;

#[path = "visibility/editor.rs"]
mod editor;
#[path = "visibility/overscan.rs"]
mod overscan;
#[path = "visibility/rows.rs"]
mod rows;

pub(super) fn later_line() {
    rows::later_line();
}
pub(super) fn collapsed_properties() {
    rows::collapsed_properties();
}
pub(super) fn clipped_overscan() {
    overscan::run();
}
pub(super) fn clipped_editor() {
    editor::run();
}

fn clip_of(h: &Ui, text: &str) -> Rect {
    fn has_text(shape: &egui::epaint::Shape, expected: &str) -> bool {
        match shape {
            egui::epaint::Shape::Text(text) => text.galley.job.text == expected,
            egui::epaint::Shape::Vec(shapes) => {
                shapes.iter().any(|shape| has_text(shape, expected))
            }
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .find(|shape| has_text(&shape.shape, text))
        .expect("an actual marker text shape supplies the list clip")
        .clip_rect
}

fn properties_label(h: &mut Ui, fixture: &Fixture, address: &MarkerAddress) -> String {
    let (time, label) = fixture.marker(h, address);
    format!("{}  {label}", time.timecode(app(h).frame_rate()))
}

fn show_properties(h: &mut Ui, fixture: &Fixture) {
    h.set_size(egui::vec2(1440.0, 1800.0));
    app(h).state.selection = vec![fixture.clip];
    app(h).settings.show_properties = true;
    h.remove_cursor();
    settle(h);
    assert!(!app(h).state.markers.open);
}
