//! Allocation traffic in the real caption widgets, excluding fixture construction.
//!
//! This is not a wall-clock, GPU, whole-editor, or process-memory benchmark.

#[path = "../../ct-engine/tests/plain_captions/allocation.rs"]
mod allocation;
#[path = "caption_ui_storage/mod.rs"]
mod caption_ui_storage;

use caption_ui_storage::{Fixture, Surface};

const PAINT_BUDGET: usize = 2 * 1024 * 1024;

fn check(surface: Surface) {
    let mut fixture = Fixture::new();
    // Each baseline full-cue clone necessarily copies at least this much hidden
    // text. The original document retained by CaptionTrack is NOT counted here.
    assert!(fixture.hidden_text_bytes() >= 8 * PAINT_BUDGET);
    for _ in 0..3 {
        fixture.paint(surface);
    }
    fixture.assert_preserved();
    let bytes = fixture.paint(surface);
    fixture.assert_preserved();
    fixture.assert_undo_redo_preserved();
    eprintln!("{surface:?}: {bytes} bytes of scoped Rust allocation traffic");
    assert!(
        bytes < PAINT_BUDGET,
        "{surface:?} allocated {bytes} bytes while only the small visible cue was needed; \
         the budget is {PAINT_BUDGET} bytes of current-thread allocation traffic"
    );
}

#[test]
fn drawer_does_not_copy_unseen_imported_caption_payload() {
    check(Surface::Drawer);
}

#[test]
fn lane_does_not_copy_offscreen_imported_caption_payload() {
    check(Surface::Lane);
}
