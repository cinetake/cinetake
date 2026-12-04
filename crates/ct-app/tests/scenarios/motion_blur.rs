//! Generated real visual-effect drawer acceptance; no native input or media.
use super::*;
use ct_model::{Clip, ClipSource, Time};
use egui::accesskit::Role;

pub fn drawer_control_flow() {
    retained_drawer_control_flow();
    camera_blur_transition::flow();
}

fn retained_drawer_control_flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let id = app(&mut h)
        .edit("Generated transform blur fixture", |p| {
            p.settings.canvas = [640, 360];
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(4.0),
                    ClipSource::Color([200, 70, 30, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    let a = app(&mut h);
    a.state.selection = vec![id];
    a.state.active_tool = ct_app::ui::tools::Tool::VisualFx;
    a.settings.show_tools = true;
    a.settings.show_properties = true;
    a.state.playhead = Time::from_seconds(1.0);
    let before = a.project().clone();
    let undo = a.doc.editor.undo_id();
    h.run_idle();
    // The real existing control and rendered image establish the selected surface.
    h.get_by_role_and_label(Role::Button, "Drop shadow");
    h.render()
        .expect("actual generated visual-effects GPU frame");
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert!(
        h.query_by_role_and_label(Role::Button, "Transform motion blur")
            .is_some(),
        "actual visual-effects drawer must offer Transform motion blur"
    );
}

fn fixture(language: Language) -> (Harness<'static, Option<EditorApp>>, ct_model::ClipId) {
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.run_idle();
    let id = app(&mut h)
        .edit("Generated blur controls", |p| {
            p.settings.canvas = [640, 360];
            p.settings.background = [24, 32, 48, 255];
            let mut clip = Clip::new(
                Time::from_seconds(1.0),
                Time::from_seconds(4.0),
                ClipSource::Color([80, 180, 220, 192]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.35;
            p.timeline.insert_clip(0, clip)
        })
        .unwrap();
    let a = app(&mut h);
    a.state.selection = vec![id];
    a.state.active_tool = ct_app::ui::tools::Tool::VisualFx;
    a.settings.show_tools = true;
    a.settings.show_properties = true;
    a.state.playhead = Time::from_seconds(2.0);
    a.state.timeline.request_fit();
    h.run_idle();
    (h, id)
}

fn click_label(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_idle();
}

fn set_ms(h: &mut Harness<'static, Option<EditorApp>>, value: f64) {
    let label = ct_i18n::tr("fx-motion-exposure");
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
        },
    ));
    h.run_idle();
}

fn exposure(h: &mut Harness<'static, Option<EditorApp>>, id: ct_model::ClipId) -> Time {
    app(h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .effects
        .motion_blur
        .as_ref()
        .expect("selected clip has transform motion blur")
        .exposure
}

fn mutable_clip(project: &mut ct_model::Project, id: ct_model::ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}

fn assert_history(
    h: &mut Harness<'static, Option<EditorApp>>,
    action: Action,
    expected: &ct_model::Project,
) {
    app(h).state.run(action);
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        expected,
        "one effect edit is one Undo"
    );
}

pub fn controls_flow() {
    use ct_app::ui::visual_fx::{FxKind, commands::Command};
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let (mut h, id) = fixture(language);
        let before = app(&mut h).root_project().clone();
        let added_label = ct_i18n::tr("visual-fx-motion-blur");
        click_label(&mut h, &added_label);
        assert_eq!(exposure(&mut h, id), Time::from_millis(20));
        let added = app(&mut h).root_project().clone();
        let mut expected = before.clone();
        mutable_clip(&mut expected, id).effects.motion_blur = Some(ct_model::effects::MotionBlur {
            exposure: Time::from_millis(20),
            include_camera: false,
            include_content: false,
        });
        assert_eq!(added, expected, "drawer changes only the selected effect");
        assert_history(&mut h, Action::Undo, &before);
        assert_history(&mut h, Action::Redo, &added);
        set_ms(&mut h, 37.125);
        assert_eq!(exposure(&mut h, id), Time(26_195_400));
        let changed = app(&mut h).root_project().clone();
        let json = changed.to_json(None).unwrap();
        assert!(json.contains("\"motion_blur\""));
        assert_eq!(ct_model::Project::from_json(&json, None).unwrap(), changed);
        screenshot(&mut h, &format!("phase13-motion-controls-{suffix}"));
        assert_history(&mut h, Action::Undo, &added);
        assert_history(&mut h, Action::Redo, &changed);
        click_label(&mut h, &Command::Reset(FxKind::MotionBlur).label());
        assert_eq!(exposure(&mut h, id), Time::from_millis(20));
        assert_history(&mut h, Action::Undo, &changed);
        click_label(&mut h, &Command::Remove(FxKind::MotionBlur).label());
        assert_eq!(app(&mut h).root_project(), &before);
        assert_history(&mut h, Action::Undo, &changed);

        // Existing imported tick precision must survive paint and a no-motion click.
        app(&mut h)
            .edit("Generated exact exposure", |p| {
                mutable_clip(p, id)
                    .effects
                    .motion_blur
                    .as_mut()
                    .unwrap()
                    .exposure = Time(14_112_007);
                Ok(())
            })
            .unwrap();
        h.run_idle();
        let exact = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let label = ct_i18n::tr("fx-motion-exposure");
        h.get_by_role_and_label(Role::SpinButton, &label)
            .scroll_to_me();
        h.run_idle();
        h.get_by_role_and_label(Role::SpinButton, &label).click();
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &exact);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(exposure(&mut h, id), Time(14_112_007));
    }
}

pub fn pointer_and_lock_flow() {
    use ct_app::ui::visual_fx::{FxKind, FxPayload, commands::Command};
    let (mut h, id) = fixture(Language::English);
    click_label(&mut h, "Transform motion blur");
    let label = ct_i18n::tr("fx-motion-exposure");
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let start = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(start));
    h.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    let end = start + egui::vec2(45.0, 0.0);
    h.event(egui::Event::PointerMoved(end));
    h.run_steps(1);
    assert_ne!(
        app(&mut h).root_project(),
        &before,
        "held pointer edits real exposure"
    );
    h.event(egui::Event::PointerButton {
        pos: end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_idle();
    let after = app(&mut h).root_project().clone();
    assert!(exposure(&mut h, id) > Time::from_millis(20));
    assert_history(&mut h, Action::Undo, &before);
    assert_history(&mut h, Action::Redo, &after);
    app(&mut h)
        .edit("Lock selected track", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let locked = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(
        h.get_by_role_and_label(Role::SpinButton, &label)
            .accesskit_node()
            .is_disabled()
    );
    set_ms(&mut h, 80.0);
    for command in [
        Command::Reset(FxKind::MotionBlur),
        Command::Remove(FxKind::MotionBlur),
    ] {
        assert!(!command.enabled(app(&mut h)));
        command.execute(app(&mut h));
    }
    ct_app::ui::visual_fx::apply(app(&mut h), &[id], FxPayload::Effect(FxKind::MotionBlur));
    assert_eq!(app(&mut h).root_project(), &locked);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}

pub fn palette_and_scope_flow() {
    use ct_app::ui::visual_fx::{FxKind, FxPayload, commands::Command};
    let (mut h, id) = fixture(Language::English);
    let ctx = h.ctx.clone();
    let command = ct_app::palette_commands::all()
        .into_iter()
        .find(|c| c.stable_id() == "visual.add.visual-fx-motion-blur")
        .expect("named motion blur Add command");
    let before = app(&mut h).root_project().clone();
    assert!(command.enabled(app(&mut h)));
    command.execute(app(&mut h), &ctx);
    h.run_idle();
    let added = app(&mut h).root_project().clone();
    assert_eq!(exposure(&mut h, id), Time::from_millis(20));
    assert_history(&mut h, Action::Undo, &before);
    click_label(&mut h, "Transform motion blur");
    assert_eq!(
        app(&mut h).root_project(),
        &added,
        "drawer and palette share the edit"
    );
    let group = app(&mut h)
        .edit("Generated group", |p| p.timeline.group_clips(&[id]))
        .unwrap();
    app(&mut h)
        .edit_root("Lock ancestor", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    app(&mut h).doc.editor.focus(vec![group]);
    h.run_idle();
    let child = app(&mut h).project().timeline.all_clip_ids()[0];
    app(&mut h).state.selection = vec![child];
    h.run_idle();
    let locked = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(app(&mut h).is_focused_scope_locked());
    assert!(!command.enabled(app(&mut h)));
    command.execute(app(&mut h), &ctx);
    ct_app::ui::visual_fx::apply(app(&mut h), &[child], FxPayload::Effect(FxKind::MotionBlur));
    for command in [
        Command::Reset(FxKind::MotionBlur),
        Command::Remove(FxKind::MotionBlur),
    ] {
        assert!(!command.enabled(app(&mut h)));
        command.execute(app(&mut h));
    }
    assert_eq!(app(&mut h).root_project(), &locked);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}

#[path = "motion_blur/owners.rs"]
pub(super) mod owners;

#[path = "motion_blur/camera.rs"]
pub(super) mod camera;

#[path = "motion_blur/content.rs"]
pub(super) mod content;

#[path = "motion_blur/camera_blur_transition.rs"]
mod camera_blur_transition;
