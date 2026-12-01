//! Current-thread allocation traffic in real marker widgets, not process memory.
#[path = "../../ct-engine/tests/plain_captions/allocation.rs"]
mod allocation;
#[path = "marker_ui_storage/mod.rs"]
mod marker_ui_storage;

use marker_ui_storage::{Fixture, Surface};

const PAINT_BUDGET: usize = 512 * 1024;

fn check(surface: Surface) {
    let mut fixture = Fixture::new(surface);
    assert!(fixture.hidden_text_bytes() >= 4 * PAINT_BUDGET);
    // Settle window sizing, font atlases and egui layout caches before measuring.
    // The final pass separately proves that the intended real widgets painted.
    for _ in 0..3 {
        fixture.warm(surface);
    }
    fixture.assert_preserved();
    let bytes = fixture.paint(surface);
    fixture.assert_preserved();
    fixture.assert_undo_redo_preserved();
    eprintln!("{surface:?}: {bytes} bytes of current-thread Rust allocation traffic");
    assert!(
        bytes < PAINT_BUDGET,
        "{surface:?} allocated {bytes} bytes while hidden marker labels are outside the viewport; \
         budget {PAINT_BUDGET} counts allocation traffic, not retained memory"
    );
}

#[test]
fn marker_list_does_not_copy_unseen_label_payload() {
    check(Surface::List);
}

#[test]
fn clip_marker_flags_do_not_copy_offscreen_label_payload() {
    check(Surface::Flags);
}

fn check_extra(paint: fn(&mut Fixture) -> usize, name: &str) {
    let mut fixture = Fixture::new(Surface::Flags);
    assert!(fixture.hidden_text_bytes() >= 4 * PAINT_BUDGET);
    for _ in 0..3 {
        paint(&mut fixture);
    }
    fixture.assert_preserved();
    let bytes = paint(&mut fixture);
    fixture.assert_preserved();
    fixture.assert_undo_redo_preserved();
    eprintln!("{name}: {bytes} bytes of current-thread Rust allocation traffic");
    assert!(
        bytes < PAINT_BUDGET,
        "{name} copied hidden marker payload: {bytes} bytes, budget {PAINT_BUDGET}"
    );
}

#[test]
fn closed_clip_marker_properties_do_not_copy_label_payload() {
    check_extra(Fixture::closed_properties, "closed marker Properties");
}

#[test]
fn marker_command_eligibility_does_not_copy_label_payload() {
    check_extra(Fixture::command_eligibility, "marker command eligibility");
}

#[test]
fn opened_clip_marker_properties_do_not_copy_hidden_label_payload() {
    check_extra(Fixture::opened_properties, "open marker Properties");
}
