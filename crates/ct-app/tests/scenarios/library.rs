use super::*;

fn name(h: &mut Harness<'static, Option<EditorApp>>, text: &str) {
    h.get_by_label("Library asset name").click();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Library asset name").type_text(text);
    h.run_idle();
}

pub fn flow() {
    use ct_app::app::Pending;
    use ct_app::asset_library::{AssetKind, AssetLibrary};
    use ct_app::ui::tools::Tool;
    use ct_model::{Annotation, Clip, ClipSource, Time};
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("library-smoke-{stamp}"));
    let store = AssetLibrary::new(root.clone());
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.library.root = Some(root.clone());
    app(&mut h).state.active_tool = Tool::Library;
    app(&mut h).settings.show_tools = true;
    let (color, text) = app(&mut h)
        .edit("Library fixture", |p| {
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Color([30, 70, 130, 255]),
                Time::ZERO,
                None,
            );
            clip.effects.shadow = Some(Default::default());
            let color = p.timeline.insert_clip(0, clip)?;
            let text = p.timeline.insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Annotation(Box::new(Annotation::text("Reusable title"))),
                    Time::ZERO,
                    None,
                ),
            )?;
            Ok((color, text))
        })
        .unwrap();
    app(&mut h).state.selection = vec![color, text];
    h.run_idle();
    name(&mut h, "Reusable intro");
    h.get_by_label("Save selection").click();
    h.run_idle();
    run_until(&mut h, |a| !a.state.library.is_saving());
    assert_eq!(store.scan().unwrap().entries.len(), 1);
    app(&mut h).state.selection = vec![color];
    name(&mut h, "Soft frame");
    h.get_by_label("Save effect preset").click();
    h.run_idle();
    run_until(&mut h, |a| !a.state.library.is_saving());
    assert_eq!(store.scan().unwrap().entries.len(), 2);
    // A fresh project and drawer reload the durable store rather than session state.
    app(&mut h).perform(Pending::NewProject);
    app(&mut h).state.library.root = Some(root.clone());
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Reusable intro")
        .click();
    h.run_idle();
    let empty = app(&mut h).root_project().clone();
    h.get_by_label("Insert at playhead").click();
    h.run_idle();
    let inserted = app(&mut h).state.selection[0];
    assert!(matches!(
        app(&mut h)
            .project()
            .timeline
            .clip(inserted)
            .unwrap()
            .source,
        ClipSource::Group(_)
    ));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &empty);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let before_drop = app(&mut h).root_project().clone();
    app(&mut h).state.timeline.pixels_per_second = 80.0;
    app(&mut h).state.timeline.snapping = false;
    h.run_idle();
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::Button, "Reusable intro")
        .rect()
        .center();
    let count = app(&mut h).project().timeline.tracks.len();
    let to = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(4.0), 0, count);
    drag_between(&mut h, from, to);
    h.run_idle();
    let dropped = app(&mut h).state.selection[0];
    assert_ne!(dropped, inserted);
    assert_eq!(
        app(&mut h).project().timeline.clip(dropped).unwrap().start,
        Time::from_seconds(4.0)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before_drop,
        "one drop creates one undo step"
    );
    app(&mut h).state.selection = vec![inserted];
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Soft frame")
        .click();
    h.run_idle();
    h.get_by_label("Apply to selected clips").click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(inserted)
            .unwrap()
            .effects
            .shadow
            .is_some()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(inserted)
            .unwrap()
            .effects
            .shadow
            .is_none()
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10a-library-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Reusable intro")
        .click();
    h.run_idle();
    name(&mut h, "Renamed intro");
    h.get_by_label("Rename asset").click();
    h.run_idle();
    assert!(
        store
            .scan()
            .unwrap()
            .entries
            .iter()
            .any(|e| e.name == "Renamed intro")
    );
    let before_remove = app(&mut h).root_project().clone();
    h.get_by_label("Remove from library").click();
    h.run_idle();
    let remaining = store.scan().unwrap().entries;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].kind, AssetKind::Effects);
    assert_eq!(
        app(&mut h).root_project(),
        &before_remove,
        "archiving the library source preserves placed instances"
    );
}
