use super::*;

#[test]
fn native_125_percent_converts_the_entire_physical_monitor_once() {
    assert_eq!(
        position([-2560, -200], [2560, 1440], 1.25, 1.0),
        pos2(-1239.0, -148.0)
    );
}

#[test]
fn native_200_percent_converts_the_entire_physical_monitor_once() {
    assert_eq!(
        position([-2560, -200], [2560, 1440], 2.0, 1.0),
        pos2(-855.0, -88.0)
    );
}

#[test]
fn ui_zoom_is_part_of_the_position_scale_not_a_second_native_conversion() {
    let zoomed = position([-2560, -200], [2560, 1440], 1.0, 2.0);
    let native = position([-2560, -200], [2560, 1440], 2.0, 1.0);
    assert_eq!(zoomed, pos2(-855.0, -88.0));
    assert_eq!(native, zoomed);
}

#[test]
fn mixed_native_and_ui_scale_preserves_physical_target() {
    let position = position([-2560, -200], [2560, 1440], 1.5, 1.5);
    let physical = position * 2.25;
    // Physical bar width is 430*2.25 = 967.5; target center is -1280.
    assert!((physical.x - -1763.75).abs() < 0.001);
    assert!((physical.y - -173.0).abs() < 0.001);
}
