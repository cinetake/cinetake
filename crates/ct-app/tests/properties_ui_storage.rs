//! Actual selected Properties paint, excluding model construction and history.
#[path = "../../ct-engine/tests/plain_captions/allocation.rs"]
mod allocation;
#[path = "properties_ui_storage/mod.rs"]
mod properties_ui_storage;

use properties_ui_storage::Fixture;
const PAINT_BUDGET: usize = 512 * 1024;

fn check(large: bool) {
    check_with(Fixture::new, large);
}

fn check_with(build: fn(bool) -> Fixture, large: bool) {
    let mut fixture = build(large);
    if large {
        assert!(fixture.hidden_text_bytes() >= 4 * PAINT_BUDGET);
    } else {
        assert!(fixture.hidden_text_bytes() < PAINT_BUDGET / 8);
    }
    for _ in 0..3 {
        fixture.paint();
    }
    fixture.assert_preserved();
    let bytes = fixture.paint();
    fixture.assert_preserved();
    fixture.assert_undo_redo_preserved();
    eprintln!("selected Properties, large={large}: {bytes} current-thread allocated bytes");
    assert!(
        bytes < PAINT_BUDGET,
        "actual Properties copied hidden payload: {bytes} bytes, budget {PAINT_BUDGET}; \
         current-thread allocation traffic, not RSS or native memory"
    );
}

#[test]
fn selected_group_properties_do_not_recopy_hidden_child_payload() {
    check(true);
}

#[test]
fn small_selected_group_properties_remain_visible_without_model_edits() {
    check(false);
}

#[test]
fn selected_color_properties_do_not_recopy_hidden_marker_payload() {
    check_with(Fixture::color, true);
}

#[test]
fn small_selected_color_properties_remain_visible_without_model_edits() {
    check_with(Fixture::color, false);
}

#[test]
fn selected_still_group_properties_do_not_recopy_hidden_child_payload() {
    check_with(Fixture::still_group, true);
}

#[test]
fn small_selected_still_group_properties_remain_visible_without_model_edits() {
    check_with(Fixture::still_group, false);
}
