//! Actual opt-in control/shared palette/history and visible fail-closed frame.
use super::*;
use ct_app::ui::visual_fx::{FxKind, commands::Command};
use ct_model::{
    Animatable, Easing,
    camera::{CameraView, CompositionCamera},
    transition::{Direction, Transition, TransitionKind},
};

fn includes(h: &mut Harness<'static, Option<EditorApp>>, id: ct_model::ClipId) -> bool {
    app(h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .effects
        .motion_blur
        .unwrap()
        .include_camera
}

fn click_camera(h: &mut Harness<'static, Option<EditorApp>>) {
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

pub fn flow() {
    let (mut h, id) = fixture(Language::English);
    app(&mut h)
        .edit("Generated owning camera", |project| {
            let mut view = Animatable::constant(CameraView {
                center: [0.35, 0.5],
                extent: 0.5,
            });
            view.set_at(
                Time::ZERO,
                CameraView {
                    center: [0.35, 0.5],
                    extent: 0.5,
                },
                true,
            );
            view.set_at(
                Time::from_millis(5000),
                CameraView {
                    center: [0.65, 0.5],
                    extent: 0.5,
                },
                true,
            );
            for key in &mut view.keyframes {
                key.easing = Easing::Linear;
            }
            project.timeline.camera = Some(CompositionCamera { view });
            Ok(())
        })
        .unwrap();
    h.run_idle();
    click_label(&mut h, "Transform motion blur");
    let added = app(&mut h).root_project().clone();
    assert!(!includes(&mut h, id));
    let duration = added.timeline.clip(id).unwrap().duration;
    let ctx = h.ctx.clone();
    let include = ct_app::palette_commands::all()
        .into_iter()
        .find(|command| command.stable_id() == "visual.motion-blur.camera.include")
        .unwrap();
    let exclude = ct_app::palette_commands::all()
        .into_iter()
        .find(|command| command.stable_id() == "visual.motion-blur.camera.exclude")
        .unwrap();
    assert!(include.enabled(app(&mut h)));
    assert!(!exclude.enabled(app(&mut h)));
    click_camera(&mut h);
    let enabled = app(&mut h).root_project().clone();
    let mut expected = added.clone();
    mutable_clip(&mut expected, id)
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .include_camera = true;
    assert_eq!(
        enabled, expected,
        "checkbox changes only the existing boolean"
    );
    assert_eq!(exposure(&mut h, id), Time::from_millis(20));
    assert!(!include.enabled(app(&mut h)));
    assert!(exclude.enabled(app(&mut h)));
    let undo = app(&mut h).doc.editor.undo_id();
    include.execute(app(&mut h), &ctx);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &enabled);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "equal disabled palette choice is inert"
    );
    assert_history(&mut h, Action::Undo, &added);
    assert_history(&mut h, Action::Redo, &enabled);

    set_ms(&mut h, 37.125);
    assert_eq!(exposure(&mut h, id), Time(26_195_400));
    assert!(
        includes(&mut h, id),
        "duration must preserve the current opt-in"
    );
    let exposure_changed = app(&mut h).root_project().clone();
    exclude.execute(app(&mut h), &ctx);
    h.run_idle();
    let excluded = app(&mut h).root_project().clone();
    assert!(!includes(&mut h, id));
    assert_eq!(exposure(&mut h, id), Time(26_195_400));
    assert_history(&mut h, Action::Undo, &exposure_changed);
    assert_history(&mut h, Action::Undo, &enabled);
    assert_history(&mut h, Action::Redo, &exposure_changed);
    assert_history(&mut h, Action::Redo, &excluded);
    include.execute(app(&mut h), &ctx);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &exposure_changed,
        "palette and checkbox share the same edit"
    );
    click_label(&mut h, &Command::Reset(FxKind::MotionBlur).label());
    assert!(!includes(&mut h, id));
    assert_eq!(exposure(&mut h, id), Time::from_millis(20));
    assert_history(&mut h, Action::Undo, &exposure_changed);
    assert_eq!(
        app(&mut h).project().timeline.clip(id).unwrap().duration,
        duration
    );
    h.render().expect("generated moving-camera opt-in frame");
    screenshot(&mut h, "phase13-motion-camera-option");
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("motion-camera.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    let json = std::fs::read_to_string(&saved).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        38
    );
    let reopened = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &exposure_changed);
    app(&mut h).doc = reopened;
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    assert!(includes(&mut h, id));

    // Hold a real checkbox press across equal-numbered Editor replacement.
    let label = ct_i18n::tr("fx-motion-include-camera");
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_idle();
    let position = h
        .get_by_role_and_label(Role::CheckBox, &label)
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(position));
    h.event(egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    let before = app(&mut h).root_project().clone();
    let history = (
        app(&mut h).doc.editor.revision(),
        app(&mut h).doc.editor.undo_id(),
        app(&mut h).doc.editor.redo_id(),
    );
    let replacement = app(&mut h).doc.editor.clone();
    app(&mut h).doc.editor = replacement;
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "stale checkbox release cannot edit replacement owner"
    );
    assert_eq!(
        (
            app(&mut h).doc.editor.revision(),
            app(&mut h).doc.editor.undo_id(),
            app(&mut h).doc.editor.redo_id()
        ),
        history
    );
    app(&mut h)
        .edit_root("Generated lock", |project| {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    assert!(
        h.get_by_role_and_label(Role::CheckBox, &label)
            .accesskit_node()
            .is_disabled()
    );
    let locked = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(!include.enabled(app(&mut h)) && !exclude.enabled(app(&mut h)));
    exclude.execute(app(&mut h), &ctx);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &locked);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_history(&mut h, Action::Undo, &before);

    app(&mut h)
        .edit(
            "Generated unsupported moving-camera picture transition",
            |project| {
                mutable_clip(project, id).transitions.start = Some(Transition {
                    kind: TransitionKind::Cube(Direction::Left),
                    duration: Time::from_millis(1000),
                    easing: None,
                });
                Ok(())
            },
        )
        .unwrap();
    app(&mut h).state.playhead = Time::from_millis(1500);
    h.run_idle();
    let refused = app(&mut h).root_project().clone();
    assert!(
        refused.to_json(None).is_ok(),
        "unsupported rendering combination stays saveable"
    );
    let message = ct_i18n::tr("fx-motion-camera-transition-unavailable");
    h.get_by_role_and_label(Role::Label, &message);
    assert!(matches!(
        ct_engine::export::render_frame(&refused, Time::from_millis(1500), [160, 90], None),
        Err(ct_engine::export::ExportError::MotionBlurSample(_))
    ));
    assert_eq!(app(&mut h).root_project(), &refused);
    click_camera(&mut h);
    assert!(!includes(&mut h, id));
    assert!(h.query_by_role_and_label(Role::Label, &message).is_none());
    ct_engine::export::render_frame(
        app(&mut h).root_project(),
        Time::from_millis(1500),
        [160, 90],
        None,
    )
    .expect("explicit camera disable restores the legacy transition path");
    assert_eq!(
        app(&mut h).project().timeline.clip(id).unwrap().duration,
        duration
    );
}
