use super::*;

fn monitor() -> Monitor {
    Monitor {
        id: "DISPLAY2".into(),
        origin: [-2560, -200],
        size: [2560, 1440],
    }
}

#[test]
fn selection_uses_one_rectangle_for_pixels_and_cursor_coordinates() {
    let selection = Selection::new(monitor(), [120, 70, 1280, 720]).unwrap();
    assert_eq!(selection.desktop_origin(), [-2440, -130]);
    assert_eq!(
        frame_crop(selection.rect(), monitor().size).unwrap(),
        [120, 70, 1400, 790]
    );
    assert!(Selection::new(monitor(), [2500, 0, 100, 100]).is_err());
    assert!(
        Selection::new(
            Monitor {
                origin: [i32::MAX - 10, 0],
                ..monitor()
            },
            [0, 0, 2, 2]
        )
        .is_err()
    );
}

#[test]
fn mixed_dpi_and_egui_zoom_round_trip_the_same_physical_drag() {
    for native in [1.0, 1.25, 1.5, 2.0] {
        for zoom in [0.8, 1.0, 1.25, 2.0] {
            let ppp = native * zoom;
            let m = monitor();
            let start = m.to_points([-2440.0, -130.0], ppp).unwrap();
            let end = m.to_points([-1160.0, 590.0], ppp).unwrap();
            assert_eq!(m.to_desktop(start, ppp).unwrap(), [-2440.0, -130.0]);
            assert_eq!(
                m.drag(start, end, ppp, 0.0).unwrap().rect(),
                [120, 70, 1280, 720]
            );
            assert_eq!(
                m.drag(end, start, ppp, 0.0).unwrap().rect(),
                [120, 70, 1280, 720]
            );
        }
    }
}

#[test]
fn integer_pixel_edges_survive_fractional_dpi_round_trip() {
    let m = monitor();
    for rect in [[29, 25, 640, 360], [123, 97, 1280, 720]] {
        for native in [1.0, 1.25, 1.5, 2.0] {
            for zoom in [0.8, 1.0, 1.25, 1.5] {
                let ppp = native * zoom;
                let [x, y, width, height] = rect;
                let start = [
                    f64::from(m.origin[0]) + f64::from(x),
                    f64::from(m.origin[1]) + f64::from(y),
                ];
                let end = [start[0] + f64::from(width), start[1] + f64::from(height)];
                let selection = m
                    .drag(
                        m.to_points(start, ppp).unwrap(),
                        m.to_points(end, ppp).unwrap(),
                        ppp,
                        0.0,
                    )
                    .unwrap();
                assert_eq!(
                    selection.rect(),
                    rect,
                    "native scale {native}, UI zoom {zoom}"
                );
            }
        }
    }
}

#[test]
fn drag_clamps_to_the_selected_display_and_snaps_in_screen_points() {
    let m = monitor();
    assert_eq!(
        m.drag([-80.0, -20.0], [3000.0, 1800.0], 1.0, 0.0)
            .unwrap()
            .rect(),
        [0, 0, 2560, 1440]
    );
    for ppp in [1.0, 1.25, 1.5, 2.0] {
        let start = [6.0, 6.0];
        let end = [2560.0 / ppp - 6.0, 1440.0 / ppp - 6.0];
        assert_eq!(
            m.drag(start, end, ppp, 6.0).unwrap().rect(),
            [0, 0, 2560, 1440]
        );
        assert!(m.drag(start, end, ppp, 5.0).unwrap().rect()[0] > 0);
    }
    assert!(m.drag([-20.0, -20.0], [-10.0, -10.0], 1.0, 0.0).is_err());
    assert!(m.drag([10.0, 10.0], [10.1, 10.1], 1.0, 0.0).is_err());
}

#[test]
fn presets_and_fractional_edges_have_explicit_even_pixel_rounding() {
    let m = Monitor {
        size: [1919, 1079],
        ..monitor()
    };
    assert_eq!(m.preset([1920, 1080]).unwrap().rect(), [0, 0, 1918, 1078]);
    assert_eq!(m.preset([640, 360]).unwrap().rect(), [639, 359, 640, 360]);
    assert!(m.preset([1, 100]).is_err());
    assert_eq!(
        m.drag([10.2, 20.8], [111.4, 71.2], 1.0, 0.0)
            .unwrap()
            .rect(),
        [10, 20, 102, 52]
    );
    assert_eq!(
        m.drag([29.0 - 1e-7, 25.0], [669.0, 385.0], 1.0, 0.0)
            .unwrap()
            .rect(),
        [28, 25, 640, 360]
    );
    assert_eq!(
        m.drag([29.0 + 1e-7, 25.0], [669.0, 385.0], 1.0, 0.0)
            .unwrap()
            .rect(),
        [29, 25, 640, 360]
    );
    assert!(
        Selection::new(m, [0, 0, 1919, 1079]).is_err(),
        "numeric input is validated rather than silently rounded"
    );
}

#[test]
fn monitor_identity_survives_order_but_not_changed_or_duplicate_targets() {
    let selection = monitor().preset([1280, 720]).unwrap();
    let other = Monitor {
        id: "DISPLAY1".into(),
        origin: [0, 0],
        size: [1920, 1080],
    };
    assert_eq!(
        selection.revalidate(&[other.clone(), monitor()]).unwrap(),
        &monitor()
    );
    assert!(selection.revalidate(&[other]).is_err());
    assert!(
        selection
            .revalidate(&[Monitor {
                origin: [-2560, 0],
                ..monitor()
            }])
            .is_err()
    );
    assert!(
        selection
            .revalidate(&[Monitor {
                size: [1920, 1080],
                ..monitor()
            }])
            .is_err()
    );
    assert!(selection.revalidate(&[monitor(), monitor()]).is_err());
}

#[test]
fn geometry_rejects_nonfinite_values_and_unrepresentable_desktops() {
    for ppp in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(monitor().drag([0.0; 2], [100.0; 2], ppp, 0.0).is_err());
        assert!(monitor().to_points([0.0; 2], ppp).is_err());
    }
    assert!(
        monitor()
            .drag([f64::NAN, 0.0], [100.0; 2], 1.0, 0.0)
            .is_err()
    );
    assert!(monitor().drag([0.0; 2], [100.0; 2], 1.0, -1.0).is_err());
    assert!(
        Selection::new(
            Monitor {
                size: [u32::MAX, 100],
                ..monitor()
            },
            [0, 0, 2, 2]
        )
        .is_err()
    );
}

#[test]
fn bounded_generated_drags_preserve_crop_origin_and_even_dimensions() {
    let mut seed = 0x13579bdfu32;
    for _ in 0..2000 {
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed % 4000) as f64 - 400.0
        };
        let start = [next(), next()];
        let end = [next(), next()];
        if let Ok(s) = monitor().drag(start, end, 1.25, 5.0) {
            let [x, y, w, h] = s.rect();
            assert!(w >= 2 && h >= 2 && w.is_multiple_of(2) && h.is_multiple_of(2));
            assert!(x + w <= 2560 && y + h <= 1440);
            assert_eq!(s.desktop_origin(), [-2560 + x as i32, -200 + y as i32]);
            assert_eq!(
                frame_crop(s.rect(), monitor().size).unwrap(),
                [x, y, x + w, y + h]
            );
        }
    }
}
