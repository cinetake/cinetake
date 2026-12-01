//! Camera commands, timeline scope and real pointer gestures share root history.
use super::*;
use egui::accesskit::Role;

#[path = "composition_camera/gestures.rs"]
mod gestures;
#[path = "composition_camera/source_points.rs"]
mod source_points;
pub use gestures::flow as gestures_flow;
pub use source_points::flow as source_points_flow;

fn fixture(h: &mut Harness<'static, Option<EditorApp>>) -> ct_model::ClipId {
    use ct_model::{Clip, ClipSource, Time};
    let id = app(h)
        .edit("Camera fixture", |project| {
            project.settings.canvas = [800, 600];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(5.0),
                ClipSource::Color([35, 130, 230, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.22;
            clip.transform.position.value = [-40.0, -15.0];
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(h).state.selection = vec![id];
    app(h).state.canvas.snap_guides = false;
    id
}

fn assert_undo(
    h: &mut Harness<'static, Option<EditorApp>>,
    before: &ct_model::Project,
    undo: Option<u64>,
) {
    assert_ne!(app(h).root_project(), before, "gesture changes the model");
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        before,
        "one gesture restores the whole previous project"
    );
    assert_eq!(app(h).doc.editor.undo_id(), undo);
}

pub fn controls_flow() {
    use ct_app::ui::camera::{self, Command};
    use ct_model::{Easing, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    fixture(&mut h);
    app(&mut h).state.selection.clear();
    Command::Enable.execute(app(&mut h));
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let from = h
        .get_by_role_and_label(Role::SpinButton, "Camera zoom")
        .rect()
        .center();
    drag_between(&mut h, from, from + egui::vec2(120.0, 0.0));
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .camera
            .as_ref()
            .unwrap()
            .at(Time::ZERO)
            .extent
            < 1.0
    );
    let zoomed = app(&mut h).root_project().clone();
    assert_undo(&mut h, &before, undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &zoomed);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let overview = h
        .get_by_role_and_label(Role::Button, "Camera viewport")
        .rect();
    drag_between(
        &mut h,
        overview.center(),
        overview.center() + egui::vec2(10.0, -8.0),
    );
    h.run_idle();
    assert_undo(&mut h, &before, undo);
    let view = app(&mut h)
        .project()
        .timeline
        .camera
        .as_ref()
        .unwrap()
        .at(Time::ZERO);
    let center = overview.min
        + egui::vec2(
            view.center[0] * overview.width(),
            view.center[1] * overview.height(),
        );
    let corner = center + overview.size() * view.extent * 0.5 - egui::vec2(4.0, 4.0);
    drag_between(&mut h, corner, corner - egui::vec2(12.0, 8.0));
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .camera
            .as_ref()
            .unwrap()
            .at(Time::ZERO)
            .extent
            < view.extent
    );
    assert_undo(&mut h, &before, undo);
    Command::AddKey.execute(app(&mut h));
    h.run_idle();
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    app(&mut h).player.seek(Time::from_seconds(2.0));
    h.run_idle();
    let from = h
        .get_by_role_and_label(Role::SpinButton, "Camera center X")
        .rect()
        .center();
    drag_between(&mut h, from, from + egui::vec2(20.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .camera
            .as_ref()
            .unwrap()
            .view
            .keyframes
            .len(),
        2
    );
    Command::PreviousKey.execute(app(&mut h));
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Camera easing")
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Camera easing")
        .click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Linear").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .camera
            .as_ref()
            .unwrap()
            .view
            .keyframes[0]
            .easing,
        Easing::Linear
    );
    assert_eq!(app(&mut h).state.playhead, Time::ZERO);
    Command::NextKey.execute(app(&mut h));
    h.run_idle();
    assert_eq!(app(&mut h).state.playhead, Time::from_seconds(2.0));
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let checkbox = h.get_by_label("Track 1: follow camera");
    checkbox.scroll_to_me();
    h.run_idle();
    h.get_by_label("Track 1: follow camera").click();
    h.run_idle();
    assert!(app(&mut h).project().timeline.tracks[0].camera_exempt);
    assert_undo(&mut h, &before, undo);
    let caption = h.get_by_label("Captions follow the camera");
    caption.scroll_to_me();
    h.run_idle();
    h.get_by_label("Captions follow the camera").click();
    h.run_idle();
    assert!(app(&mut h).project().timeline.captions.camera_follow);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        h.get_by_label(&ct_i18n::tr("camera-overview"))
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("block3b-camera-{suffix}"));
        h.get_by_label(&ct_i18n::tr("camera-captions-follow"))
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("block3b-camera-follow-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    camera::Command::Remove.execute(app(&mut h));
    h.run_idle();
    assert!(!has_camera(&mut h));
    nested_scope(&mut h);
}

fn nested_scope(h: &mut Harness<'static, Option<EditorApp>>) {
    use ct_app::ui::{camera::Command, groups};
    // Group an existing picture, then keep root and child cameras distinct.
    let id = app(h).project().timeline.tracks[0].clips[0].id;
    let group = app(h)
        .edit("Group camera fixture", |p| p.timeline.group_clips(&[id]))
        .unwrap();
    Command::Enable.execute(app(h));
    let root_before = app(h).root_project().clone();
    groups::open(app(h), group);
    h.run_idle();
    assert!(app(h).project().timeline.camera.is_none());
    Command::Enable.execute(app(h));
    h.run_idle();
    let undo = app(h).doc.editor.undo_id();
    let before = app(h).root_project().clone();
    let from = h
        .get_by_role_and_label(Role::SpinButton, "Camera zoom")
        .rect()
        .center();
    drag_between(h, from, from + egui::vec2(80.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(h).root_project().timeline.camera,
        root_before.timeline.camera
    );
    h.get_by_label("Timeline tab: Main timeline").click();
    h.run_idle();
    assert_undo(h, &before, undo);
    // An ancestor lock blocks all camera mutations while navigation remains usable.
    app(h).edit("Lock group camera fixture", |p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = true;
        Ok(())
    });
    groups::open(app(h), group);
    h.run_idle();
    let locked = app(h).root_project().clone();
    let history = app(h).doc.editor.undo_id();
    for command in [
        Command::Enable,
        Command::Remove,
        Command::Reset,
        Command::AddKey,
        Command::RemoveKey,
        Command::TrackFixed,
        Command::CaptionsFollow,
    ] {
        assert!(!command.enabled(app(h)), "{command:?}");
        command.execute(app(h));
    }
    let from = h
        .get_by_role_and_label(Role::Button, "Camera viewport")
        .rect()
        .center();
    drag_between(h, from, from + egui::vec2(20.0, 10.0));
    h.run_idle();
    assert_eq!(app(h).root_project(), &locked);
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

fn has_camera(h: &mut Harness<'static, Option<EditorApp>>) -> bool {
    serde_json::to_value(app(h).root_project()).unwrap()["timeline"]
        .get("camera")
        .is_some_and(|camera| !camera.is_null())
}

pub fn activation_flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    assert!(app(&mut h).state.selection.is_empty());
    assert!(!has_camera(&mut h));
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();

    h.get_by_role_and_label(Role::Button, "Animations").click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Composition camera")
        .click();
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "opening is not activation"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert!(!app(&mut h).doc.is_dirty());

    let enable = h.get_by_role_and_label(Role::Button, "Enable composition camera");
    assert!(
        !enable.accesskit_node().is_disabled(),
        "no selected clip is required"
    );
    enable.click();
    h.run_idle();
    assert!(has_camera(&mut h));
    assert!(app(&mut h).state.selection.is_empty());
    assert!(app(&mut h).doc.is_dirty());

    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "one activation is one undo"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert!(!has_camera(&mut h));
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert!(has_camera(&mut h));
}

pub fn palette_flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    assert!(app(&mut h).state.selection.is_empty());
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();

    // The registry must expose the same operation, without a selected clip.
    let command = ct_app::palette_commands::matches("composition camera")
        .into_iter()
        .find(|command| command.label() == "Enable composition camera")
        .expect("the command palette exposes composition camera activation");
    assert!(command.enabled(app(&mut h)));

    app(&mut h).state.run(Action::CommandPalette);
    h.run_idle();
    h.event(egui::Event::Text("Enable composition camera".into()));
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Enable composition camera")
        .click();
    h.run_idle();
    assert!(app(&mut h).state.palette.is_none());
    assert!(has_camera(&mut h));
    assert!(app(&mut h).state.selection.is_empty());
    assert_eq!(
        app(&mut h).state.active_tool,
        ct_app::ui::tools::Tool::Animations
    );

    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
