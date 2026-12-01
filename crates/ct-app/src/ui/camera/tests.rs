use super::*;
use crate::app::tests::{app, harness};
use ct_model::{
    Easing, Keyframe,
    camera::{CompositionCamera, MAX_KEYS},
};
use egui_kittest::kittest::Queryable;

fn full_channel() -> CompositionCamera {
    let mut camera = CompositionCamera::default();
    camera.view.keyframes = (0..MAX_KEYS)
        .map(|index| Keyframe {
            time: Time::from_ticks(index as i64),
            value: CameraView::default(),
            easing: Easing::Linear,
        })
        .collect();
    camera
}

#[test]
fn live_camera_edit_cannot_exceed_key_limit_or_record_partial_history() {
    let mut h = harness();
    let a = app(&mut h);
    a.doc
        .editor
        .apply_untracked(|p| p.timeline.camera = Some(full_channel()));
    let before = a.root_project().clone();
    let undo = a.doc.editor.undo_id();
    set_view(
        a,
        egui::Id::new("limit"),
        Time::from_seconds(1.0),
        CameraView {
            center: [0.5, 0.5],
            extent: 0.5,
        },
    );
    a.finish_live_edit();
    assert!(
        a.root_project() == &before,
        "an over-limit live edit must leave all camera keys unchanged"
    );
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert_eq!(
        a.state.notice.as_ref().map(|notice| notice.text.as_str()),
        Some(tr("camera-error-precision").as_str())
    );
}

#[test]
fn camera_add_key_uses_actionable_limit_guidance() {
    let mut h = harness();
    let a = app(&mut h);
    a.doc
        .editor
        .apply_untracked(|p| p.timeline.camera = Some(full_channel()));
    a.state.playhead = Time::from_seconds(1.0);
    let before = a.root_project().clone();
    let undo = a.doc.editor.undo_id();
    Command::AddKey.execute(a);
    assert!(
        a.root_project() == &before,
        "an over-limit key command must leave the project unchanged"
    );
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert_eq!(
        a.state.notice.as_ref().map(|notice| notice.text.as_str()),
        Some(tr("camera-error-precision").as_str())
    );
}

#[test]
fn displaying_camera_values_at_floating_point_bounds_never_edits_the_project() {
    let mut h = harness();
    for extent in [0.1355, 0.221, 0.2685, 0.468, 0.5535] {
        let a = app(&mut h);
        a.doc.editor.apply_untracked(|p| {
            p.timeline.camera = Some(CompositionCamera {
                view: ct_model::Animatable::constant(
                    CameraView {
                        center: [1.0, 1.0],
                        extent,
                    }
                    .clamped(),
                ),
            })
        });
        open(a);
        let before = a.root_project().clone();
        let undo = a.doc.editor.undo_id();
        for _ in 0..3 {
            h.step();
        }
        let a = app(&mut h);
        assert!(
            a.root_project() == &before,
            "display alone changed a valid bounded camera at extent {extent}"
        );
        a.finish_live_edit();
        assert_eq!(a.doc.editor.undo_id(), undo);
    }
}

#[test]
fn zoom_drag_out_and_back_preserves_the_original_off_center_frame() {
    let mut h = harness();
    let a = app(&mut h);
    a.doc.editor.apply_untracked(|p| {
        p.timeline.camera = Some(CompositionCamera {
            view: ct_model::Animatable::constant(CameraView {
                center: [0.8, 0.8],
                extent: 0.2,
            }),
        })
    });
    open(a);
    let before = a.root_project().clone();
    let undo = a.doc.editor.undo_id();
    for _ in 0..3 {
        h.step();
    }
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, &tr("camera-zoom"))
        .rect()
        .center();
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    h.hover_at(from - egui::vec2(1400.0, 0.0));
    h.step();
    h.step();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .camera
            .as_ref()
            .unwrap()
            .at(Time::ZERO)
            .extent
            > 0.5,
        "the pointer must actually zoom out far enough to clamp the center"
    );
    h.hover_at(from);
    h.step();
    h.drop_at(from);
    h.step();
    let a = app(&mut h);
    a.finish_live_edit();
    assert_eq!(
        a.root_project(),
        &before,
        "returning the zoom drag restores its original center as well as extent"
    );
    assert_eq!(a.doc.editor.undo_id(), undo);
}

#[test]
fn overview_corner_drag_out_and_back_restores_the_exact_original_frame() {
    let mut h = harness();
    let a = app(&mut h);
    let view = CameraView {
        center: [0.6, 0.6],
        extent: 0.5,
    };
    a.doc.editor.apply_untracked(|p| {
        p.timeline.camera = Some(CompositionCamera {
            view: ct_model::Animatable::constant(view),
        })
    });
    open(a);
    let before = a.root_project().clone();
    let undo = a.doc.editor.undo_id();
    for _ in 0..3 {
        h.step();
    }
    let area = h
        .get_by_role_and_label(egui::accesskit::Role::Button, &tr("camera-overview"))
        .rect();
    let center = area.min
        + egui::vec2(
            view.center[0] * area.width(),
            view.center[1] * area.height(),
        );
    let from = center + area.size() * view.extent * 0.5 - egui::vec2(4.0, 4.0);
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    h.hover_at(from + egui::vec2(20.0, 15.0));
    h.step();
    h.step();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .camera
            .as_ref()
            .unwrap()
            .at(Time::ZERO)
            .extent
            > view.extent,
        "the corner must actually resize"
    );
    h.hover_at(from);
    h.step();
    h.drop_at(from);
    h.step();
    let a = app(&mut h);
    a.finish_live_edit();
    assert_eq!(
        a.root_project(),
        &before,
        "the inset handle must not shrink the frame when the pointer returns"
    );
    assert_eq!(a.doc.editor.undo_id(), undo);
}
