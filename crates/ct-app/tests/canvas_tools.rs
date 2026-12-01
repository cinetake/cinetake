//! Workspace geometry never changes the composition; crop edits use picture axes.
use ct_app::ui::canvas::CanvasZoom;
use ct_app::ui::stage::{crop, snapping, view::View};
use ct_render::Affine2;
use egui::{Rect, pos2, vec2};

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.001, "{a} != {b}");
}

#[test]
fn workspace_pan_and_physical_zoom_round_trip_at_different_dpi() {
    let area = Rect::from_min_size(pos2(30.0, 50.0), vec2(800.0, 600.0));
    for ppp in [1.0, 1.25, 1.5, 2.0] {
        let view = View::new(
            area,
            [1920, 1080],
            CanvasZoom::Percent(100),
            ppp,
            [120.0, -80.0],
        );
        close(view.scale, 1.0 / ppp);
        let p = [315.5, 808.25];
        let back = view.to_canvas(view.to_screen(p));
        close(back[0], p[0]);
        close(back[1], p[1]);
        let changed = view.pan_after([120.0, -80.0], vec2(30.0, -15.0));
        close(changed[0], 120.0 + 30.0 * ppp);
        close(changed[1], -80.0 - 15.0 * ppp);
    }
    let fit = View::new(area, [1920, 1080], CanvasZoom::Fit, 2.0, [0.0; 2]);
    assert_eq!(fit.rect.center(), area.center());
    assert!(area.contains_rect(fit.rect));
}

#[test]
fn snapping_uses_nearest_edges_and_centres_with_a_screen_space_threshold() {
    let moving = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0));
    let target = Rect::from_min_size(pos2(400.0, 200.0), vec2(100.0, 100.0));
    let snapped = snapping::snap_move(moving, vec2(96.0, -3.0), &[target], 6.0);
    assert_eq!(snapped.delta, vec2(100.0, 0.0));
    assert_eq!(snapped.guides, [Some(400.0), Some(200.0)]);
    let outside = snapping::snap_move(moving, vec2(90.0, -10.0), &[target], 6.0);
    assert_eq!(outside.delta, vec2(90.0, -10.0));
    assert_eq!(outside.guides, [None, None]);
    let zoomed = snapping::snap_move(moving, vec2(96.0, -3.0), &[target], 6.0 / 2.0);
    assert_eq!(zoomed.delta.x, 96.0);
    assert_eq!(zoomed.delta.y, 0.0);
}

#[test]
fn crop_edges_and_corners_keep_the_opposite_edges_and_a_visible_picture() {
    let base = [0.1, 0.2, 0.3, 0.1];
    let left = crop::drag(base, crop::Grab::Edge(3), [0.15, 0.8]);
    close(left[0], 0.25);
    assert_eq!(&left[1..], &base[1..]);
    let corner = crop::drag(base, crop::Grab::Corner(2), [-0.1, -0.2]);
    close(corner[2], 0.4);
    close(corner[3], 0.3);
    assert_eq!(&corner[..2], &base[..2]);
    let collapsed = crop::drag(base, crop::Grab::Corner(0), [2.0, 2.0]);
    close(collapsed[0] + collapsed[2], 1.0 - crop::MIN_VISIBLE);
    close(collapsed[1] + collapsed[3], 1.0 - crop::MIN_VISIBLE);
    let expanded = crop::drag(base, crop::Grab::Corner(0), [-2.0, -2.0]);
    assert_eq!(&expanded[..2], &[0.0, 0.0]);
}

#[test]
fn crop_pointer_mapping_uses_display_axes_with_rotation_pan_and_corner_pin() {
    let full = Affine2::rect([350.0, 240.0], [480.0, 270.0], 37.0);
    let warp = ct_engine::composition::corner_warp(
        full,
        [[0.1, 0.0], [0.9, 0.12], [1.0, 1.0], [0.0, 0.8]],
    );
    let view = View::new(
        Rect::from_min_size(pos2(80.0, 40.0), vec2(900.0, 700.0)),
        [800, 600],
        CanvasZoom::Percent(150),
        2.0,
        [25.0, -50.0],
    );
    let mapping = crop::Mapping {
        full,
        warp,
        view,
        camera: Default::default(),
    };
    for point in [[0.0, 0.0], [0.2, 0.4], [0.8, 0.7], [1.0, 1.0]] {
        let screen = mapping.screen(point).unwrap();
        let inverse = mapping.picture(screen).unwrap();
        close(inverse[0], point[0]);
        close(inverse[1], point[1]);
    }
    let singular = crop::Mapping {
        full: Affine2::rect([0.0; 2], [0.0; 2], 0.0),
        ..mapping
    };
    assert!(singular.picture(pos2(100.0, 200.0)).is_none());
}
