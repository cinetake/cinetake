use super::*;

#[path = "project_format/monitor.rs"]
mod monitor;
#[path = "project_format/ultrawide.rs"]
mod ultrawide;

pub fn flow() {
    existing_flow();
    ultrawide::flow();
    monitor::flow();
}

fn existing_flow() {
    use ct_app::project_format::{self, FormatDraft};
    use ct_app::ui::groups;
    use ct_model::{Annotation, ClipSource, FrameRate, Time};
    use egui::accesskit::Role;

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Project format")
        .click();
    h.run_idle();
    assert!(app(&mut h).state.project_format.is_open());
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(!app(&mut h).state.project_format.is_open());
    assert!(!app(&mut h).doc.is_dirty());
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = Action::ProjectFormat.label();
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(app(&mut h).state.project_format.is_open());
    h.get_by_label("Cancel").click();
    h.run_idle();
    let clip = app(&mut h)
        .add_annotation(
            Annotation::text("Project format fixture"),
            Some(0),
            Time::from_seconds(0.017),
        )
        .unwrap();
    let group = app(&mut h)
        .edit("Group", |p| p.timeline.group_clips(&[clip]))
        .unwrap();
    app(&mut h)
        .edit("Independent group canvas", |p| {
            let clip = p
                .timeline
                .tracks
                .iter_mut()
                .flat_map(|track| &mut track.clips)
                .find(|clip| clip.id == group)
                .unwrap();
            let ClipSource::Group(group) = &mut clip.source else {
                panic!("group fixture")
            };
            group.canvas = Some([640, 360]);
            Ok(())
        })
        .unwrap();
    groups::open(app(&mut h), group);
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    project_format::open(app(&mut h));
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Canvas preset")
        .click();
    h.run_idle();
    h.get_by_label("Portrait 9:16 · 1080 × 1920").scroll_to_me();
    h.run_steps(2);
    h.run_idle();
    h.get_by_label("Portrait 9:16 · 1080 × 1920").click();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Frame rate")
        .click();
    h.run_idle();
    h.get_by_label("59.94").click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before, "draft is not an edit");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "modal blocks editor undo"
    );
    h.get_by_label("Cancel").click();
    h.run_idle();
    project_format::open(app(&mut h));
    h.run_idle();
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(3);
    assert!(!app(&mut h).state.project_format.is_open());
    assert!(matches!(
        app(&mut h).state.pending,
        Some(ct_app::app::Pending::Quit)
    ));
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).root_project(), &before);

    project_format::open(app(&mut h));
    app(&mut h).state.project_format.draft = Some(FormatDraft {
        canvas: [1080, 1920],
        frame_rate: FrameRate::FPS_59_94,
    });
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-project-format-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_label("Apply project format").click();
    h.run_idle();
    let changed = app(&mut h).root_project().clone();
    assert_eq!(changed.settings.canvas, [1080, 1920]);
    assert_eq!(changed.settings.frame_rate, FrameRate::FPS_59_94);
    assert_eq!(
        changed.timeline, before.timeline,
        "no clip or group retiming"
    );
    assert_eq!(app(&mut h).project().settings.canvas, [640, 360]);
    assert_eq!(app(&mut h).doc.editor.path(), [group]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before, "one global undo");
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &changed);

    project_format::open(app(&mut h));
    app(&mut h)
        .state
        .project_format
        .draft
        .as_mut()
        .unwrap()
        .frame_rate
        .den = 0;
    h.run_idle();
    assert!(
        h.get_by_label("Apply project format")
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(app(&mut h).root_project(), &changed);
    h.get_by_label("Cancel").click();
    h.run_idle();
    project_format::open(app(&mut h));
    app(&mut h).request(ct_app::app::Pending::NewProject);
    assert!(!app(&mut h).state.project_format.is_open());
    app(&mut h).state.pending = None;
    project_format::open(app(&mut h));
    app(&mut h).perform(ct_app::app::Pending::NewProject);
    h.run_idle();
    assert!(!app(&mut h).state.project_format.is_open());
}
