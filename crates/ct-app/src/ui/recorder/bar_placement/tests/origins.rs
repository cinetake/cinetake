use super::*;

#[test]
fn primary_display_retains_existing_top_center() {
    assert_eq!(position([0, 0], [1920, 1080], 1.0, 1.0), pos2(745.0, 12.0));
}

#[test]
fn left_display_keeps_negative_desktop_origin() {
    assert_eq!(
        position([-2560, 0], [2560, 1440], 1.0, 1.0),
        pos2(-1495.0, 12.0)
    );
}

#[test]
fn right_display_keeps_horizontal_and_vertical_offset() {
    assert_eq!(
        position([1920, 120], [2560, 1440], 1.0, 1.0),
        pos2(2985.0, 132.0)
    );
}

#[test]
fn display_above_primary_keeps_negative_top() {
    assert_eq!(
        position([0, -1440], [2560, 1440], 1.0, 1.0),
        pos2(1065.0, -1428.0)
    );
}

#[test]
fn a_display_smaller_than_the_bar_anchors_its_top_left_without_resizing() {
    assert_eq!(
        position([-300, -50], [300, 50], 1.0, 1.0),
        pos2(-300.0, -50.0)
    );
}

#[test]
fn short_display_reduces_the_top_gap_to_keep_the_bar_visible() {
    assert_eq!(
        position([100, 200], [800, 60], 1.0, 1.0),
        pos2(285.0, 204.0)
    );
}
