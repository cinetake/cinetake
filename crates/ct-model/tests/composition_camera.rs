use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::{Animatable, Easing, Keyframe, Lerp, Project, Time};

#[test]
fn camera_editor_clamping_keeps_a_finite_inside_frame_at_all_allowed_zooms() {
    for extent in [f32::NAN, f32::INFINITY, -1.0, 0.001, 0.05, 0.7, 1.0, 2.0] {
        for center in [
            [f32::NAN, f32::NEG_INFINITY],
            [-1.0, 2.0],
            [0.1, 0.9],
            [0.5; 2],
        ] {
            let view = CameraView { center, extent }.clamped();
            view.validate().unwrap();
            assert!((0.05..=1.0).contains(&view.extent));
        }
    }
    let a = CameraView {
        center: [0.025, 0.975],
        extent: 0.05,
    };
    let b = CameraView::default();
    for n in 0..1001 {
        a.lerp(b, n as f32 / 1000.0).validate().unwrap();
    }
}

#[test]
fn invalid_in_memory_camera_values_cannot_be_serialized() {
    for extent in [f32::NAN, f32::INFINITY, 0.0, 1.1] {
        let mut project = Project::default();
        project.timeline.camera = Some(CompositionCamera {
            view: Animatable::constant(CameraView {
                center: [0.5; 2],
                extent,
            }),
        });
        assert!(project.to_json(None).is_err());
    }
}

#[test]
fn neutral_camera_uses_active_values_and_not_an_unused_base_value() {
    let mut camera = CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.4, 0.6],
            extent: 0.5,
        }),
    };
    assert!(!camera.is_neutral());
    camera.view.keyframes.push(Keyframe {
        time: Time::ZERO,
        value: CameraView::default(),
        easing: Easing::Hold,
    });
    assert!(camera.is_neutral());
    assert_eq!(camera.at(Time::from_seconds(100.0)), CameraView::default());
}
