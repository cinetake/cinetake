use super::*;

pub fn flow() {
    use ct_app::ui::{groups, tools::Tool};
    use ct_model::{Clip, ClipSource, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let ids = app(&mut h)
        .edit("Group fixture", |p| {
            let a = p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(2.0),
                    Time::from_seconds(4.0),
                    ClipSource::Color([30, 60, 110, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let mut overlay = Clip::new(
                Time::from_seconds(2.0),
                Time::from_seconds(4.0),
                ClipSource::Color([80, 170, 230, 255]),
                Time::ZERO,
                None,
            );
            overlay.transform.scale.value = 0.45;
            let b = p.timeline.insert_clip(1, overlay)?;
            Ok(vec![a, b])
        })
        .unwrap();
    app(&mut h).state.selection = ids;
    app(&mut h).state.playhead = Time::from_seconds(3.0);
    h.run_idle();
    h.key_press_modifiers(Modifiers::COMMAND, Key::G);
    h.run_idle();
    let group = groups::selected(app(&mut h)).expect("group command creates one selected group");
    let grouped = app(&mut h).root_project().clone();
    h.get_by_label("Open group").click();
    h.run_idle();
    assert_eq!(app(&mut h).doc.editor.path(), [group]);
    assert_eq!(app(&mut h).timeline_end(), Time::from_seconds(4.0));
    app(&mut h).state.timeline.pixels_per_second = 80.0;
    app(&mut h).state.timeline.snapping = false;
    h.run_idle();
    let child = app(&mut h).project().timeline.tracks[0].clips[0].id;
    let count = app(&mut h).project().timeline.tracks.len();
    let from = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(1.0), 0, count);
    drag_between(&mut h, from, from + egui::vec2(40.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .root_project()
            .timeline
            .at_path(&[group])
            .unwrap()
            .clip(child)
            .unwrap()
            .start,
        Time::from_seconds(0.5)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &grouped,
        "a child drag is exactly one undo step"
    );
    // The normal caption drawer edits the group and immediately updates the root.
    app(&mut h).state.active_tool = Tool::Captions;
    app(&mut h).settings.show_tools = true;
    h.run_idle();
    h.get_by_label("Add caption").click();
    h.run_idle();
    let edited = app(&mut h).root_project().clone();
    assert_eq!(
        edited
            .timeline
            .at_path(&[group])
            .unwrap()
            .captions
            .cues
            .len(),
        1
    );
    h.get_by_label("Timeline tab: Main timeline").click();
    h.run_idle();
    assert!(app(&mut h).doc.editor.path().is_empty());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &grouped);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &edited);
    h.get_by_label("Timeline tab: Group").click();
    h.run_idle();
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("app-fixtures/group-open-tab.ctproj");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    app(&mut h).doc.save_as(&path).unwrap();
    let saved = ct_model::Project::load(&path).unwrap();
    assert_eq!(saved.timeline, app(&mut h).root_project().timeline);
    assert!(matches!(
        saved.timeline.clip(group).unwrap().source,
        ClipSource::Group(_)
    ));
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10a-groups-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_label("Timeline tab: Main timeline").click();
    h.run_idle();
    app(&mut h).state.selection = vec![group];
    h.key_press_modifiers(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::G);
    h.run_idle();
    assert!(app(&mut h).project().timeline.clip(group).is_none());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project().timeline, saved.timeline);
}
