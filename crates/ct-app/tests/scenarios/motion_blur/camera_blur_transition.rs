//! Actual checkbox -> canvas/frame pixels -> one Undo -> save/reopen, generated only.
use super::*;
use ct_model::{
    Animatable, Easing,
    camera::{CameraView, CompositionCamera},
    transition::{Transition, TransitionKind},
};

const CENTER: Time = Time::from_millis(1500);
const FRAME_SIZE: [u32; 2] = [160, 90];
const INTERIOR: [u8; 4] = [128, 44, 36, 255];

fn include_camera(h: &mut Harness<'static, Option<EditorApp>>) {
    let label = ct_i18n::tr("fx-motion-include-camera");
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_idle();
    assert!(
        !h.get_by_role_and_label(Role::CheckBox, &label)
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_idle();
}
fn interior(pixel: [u8; 4], context: &str) {
    assert_eq!(pixel[3], 255, "{context}");
    for (actual, expected) in pixel[..3].iter().zip(INTERIOR) {
        assert!(
            actual.abs_diff(expected) <= 2,
            "{context}: {pixel:?}, expected {INTERIOR:?}"
        );
    }
}
fn frame(project: &ct_model::Project) -> Vec<u8> {
    ct_engine::export::render_frame(project, CENTER, FRAME_SIZE, None)
        .expect("qualified static-own Blur plus owning camera must export a frame")
}
fn frame_interior(rgba: &[u8]) {
    assert_eq!(rgba.len(), 160 * 90 * 4);
    let offset = (42 * 160 + 75) * 4;
    interior(
        rgba[offset..offset + 4].try_into().unwrap(),
        "frame export uniform interior",
    );
}

pub(super) fn flow() {
    let (mut h, id) = fixture(Language::English);
    h.set_size(egui::vec2(1280.0, 900.0));
    app(&mut h)
        .edit(
            "Generated static-own Blur with moving owning camera",
            |project| {
                project.settings.background = [16, 24, 40, 255];
                let clip = mutable_clip(project, id);
                clip.source = ClipSource::Color([240, 64, 32, 255]);
                clip.transform.position = Animatable::constant([0.0; 2]);
                clip.transform.scale = Animatable::constant(0.25);
                clip.transform.rotation = Animatable::constant(0.0);
                clip.transitions.start = Some(Transition {
                    kind: TransitionKind::Blur,
                    duration: Time::from_millis(1000),
                    easing: Some(Easing::Linear),
                });
                let mut view = Animatable::constant(CameraView {
                    center: [0.4, 0.5],
                    extent: 0.75,
                });
                for (time, x) in [(1000, 0.4), (2000, 0.6)] {
                    view.set_at(
                        Time::from_millis(time),
                        CameraView {
                            center: [x, 0.5],
                            extent: 0.75,
                        },
                        true,
                    );
                }
                for key in &mut view.keyframes {
                    key.easing = Easing::Linear;
                }
                project.timeline.camera = Some(CompositionCamera { view });
                Ok(())
            },
        )
        .unwrap();
    app(&mut h).state.playhead = CENTER;
    h.run_idle();
    click_label(&mut h, "Transform motion blur");
    set_ms(&mut h, 200.0);
    assert_eq!(exposure(&mut h, id), Time::from_millis(200));
    let note = ct_i18n::tr("fx-motion-camera-blur-note");
    assert!(
        h.query_by_role_and_label(Role::Label, &note).is_none(),
        "the new note belongs only to included camera scope"
    );
    let excluded = app(&mut h).root_project().clone();
    let old_duration = excluded.timeline.clip(id).unwrap().duration;
    let excluded_frame = frame(&excluded);
    frame_interior(&excluded_frame);
    include_camera(&mut h);
    let enabled = app(&mut h).root_project().clone();
    let mut expected = excluded.clone();
    mutable_clip(&mut expected, id)
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .include_camera = true;
    assert_eq!(
        enabled, expected,
        "existing checkbox changes only its saved boolean"
    );
    assert_eq!(enabled.timeline.clip(id).unwrap().duration, old_duration);
    h.get_by_role_and_label(Role::Label, &note).scroll_to_me();
    h.run_idle();
    let error = ct_i18n::tr("fx-motion-camera-transition-unavailable");
    assert!(
        h.query_by_role_and_label(Role::Label, &error).is_none(),
        "qualified Blur is visible, not refused"
    );
    let capture = h.render().expect("actual qualified Blur canvas");
    let rect = app(&mut h).state.canvas.last_view;
    assert!(rect.width() > 0.0 && rect.height() > 0.0);
    let point = rect.min + egui::vec2(0.47 * rect.width(), 0.47 * rect.height());
    interior(
        capture.get_pixel(point.x as u32, point.y as u32).0,
        "actual canvas uniform interior",
    );
    let enabled_frame = frame(&enabled);
    frame_interior(&enabled_frame);
    assert_ne!(
        enabled_frame, excluded_frame,
        "camera exposure visibly changes the transition edges"
    );
    screenshot(&mut h, "phase13-motion-camera-blur-transition");
    assert_history(&mut h, Action::Undo, &excluded);
    assert!(h.query_by_role_and_label(Role::Label, &note).is_none());
    assert_history(&mut h, Action::Redo, &enabled);
    h.get_by_role_and_label(Role::Label, &note);
    assert_eq!(
        frame(app(&mut h).root_project()),
        enabled_frame,
        "Redo restores the actual shared frame path"
    );
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("camera-blur-transition.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    let reopened = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &enabled);
    app(&mut h).doc = reopened;
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = CENTER;
    h.run_idle();
    h.get_by_role_and_label(Role::Label, &note);
    assert_eq!(
        frame(app(&mut h).root_project()),
        enabled_frame,
        "saved/reopened existing schema38 renders identically"
    );
}
