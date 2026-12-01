//! Camera coordinates stay separate from workspace DPI, picture warps and fixed tracks.
use ct_app::ui::{
    canvas::CanvasZoom,
    stage::{crop, mapping::StageMap, view::View},
};
use ct_model::{
    Animatable, Project, Time,
    camera::{CameraView, CompositionCamera},
};
use egui::{Rect, pos2, vec2};

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.002, "{a} != {b}");
}

#[test]
fn camera_mapping_preserves_pointer_and_drag_units_at_native_and_zoom_dpi() {
    let mut project = Project::default();
    project.settings.canvas = [800, 600];
    project.timeline.camera = Some(CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.4, 0.6],
            extent: 0.5,
        }),
    });
    project.timeline.tracks[1].camera_exempt = true;
    for ppp in [1.0, 1.25, 1.5, 1.875, 2.0] {
        let workspace = View::new(
            Rect::from_min_size(pos2(80.0, 55.0), vec2(900.0, 700.0)),
            [800, 600],
            CanvasZoom::Percent(125),
            ppp,
            [23.0, -17.0],
        );
        for (track, scale) in [(0, 2.0), (1, 1.0)] {
            let map = StageMap::for_track(&project, track, Time::ZERO, workspace);
            assert_eq!(map.camera.scale, scale);
            let point = [321.25, 245.75];
            let actual = map.to_content(map.to_screen(point));
            close(actual[0], point[0]);
            close(actual[1], point[1]);
            let movement = [37.5, -16.25];
            let display = map.display_delta(movement);
            let actual = map.content_delta(display);
            close(actual.x, movement[0]);
            close(actual.y, movement[1]);
            let moved = map.to_content(map.to_screen(point) + display);
            close(moved[0], point[0] + movement[0]);
            close(moved[1], point[1] + movement[1]);
        }
    }
}

#[test]
fn camera_crop_inverse_keeps_source_axes_after_rotation_perspective_and_workspace_pan() {
    let full = ct_render::Affine2::rect([350.0, 240.0], [480.0, 270.0], 37.0);
    let warp = ct_engine::composition::corner_warp(
        full,
        [[0.1, 0.0], [0.9, 0.12], [1.0, 1.0], [0.0, 0.8]],
    );
    for ppp in [1.0, 1.25, 1.5, 1.875, 2.0] {
        let view = View::new(
            Rect::from_min_size(pos2(80.0, 40.0), vec2(900.0, 700.0)),
            [800, 600],
            CanvasZoom::Percent(150),
            ppp,
            [25.0, -50.0],
        );
        let camera = ct_engine::camera::CameraMap {
            scale: 2.0,
            offset: [-240.0, -180.0],
        };
        let mapping = crop::Mapping {
            full,
            warp,
            view,
            camera,
        };
        for point in [[0.0, 0.0], [0.2, 0.4], [0.8, 0.7], [1.0, 1.0]] {
            let screen = mapping.screen(point).unwrap();
            let inverse = mapping.picture(screen).unwrap();
            close(inverse[0], point[0]);
            close(inverse[1], point[1]);
            let moved = mapping
                .picture(mapping.screen([point[0] + 0.02, point[1] - 0.03]).unwrap())
                .unwrap();
            close(moved[0] - inverse[0], 0.02);
            close(moved[1] - inverse[1], -0.03);
        }
    }
}
