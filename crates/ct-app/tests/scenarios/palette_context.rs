use super::*;

pub fn flow() {
    use ct_app::palette_commands::ContextCommand as Command;
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    use ct_model::{Annotation, Clip, ClipSource, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    run(&mut h, Command::AddCaption);
    assert_eq!(app(&mut h).project().timeline.captions.cues.len(), 1);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).project().timeline.captions.cues.is_empty());

    let first = app(&mut h)
        .add_annotation(Annotation::text("First"), Some(1), Time::ZERO)
        .unwrap();
    let second = app(&mut h)
        .add_annotation(Annotation::text("Second"), Some(2), Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![first];
    h.run_idle();
    let before = app(&mut h).project().timeline.clone();
    run(&mut h, Command::EditCorners);
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(first)
            .unwrap()
            .transform
            .corner_pin
            .is_some()
    );
    run(&mut h, Command::FinishMotion);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline,
        before,
        "creating a pin is one undo command; closing its tool adds none"
    );

    app(&mut h).edit("Matte fixture", |p| {
        p.timeline.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )?;
        let source = MatteSource::Track(p.timeline.tracks[0].id);
        for id in [first, second] {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].clips[at.index].effects.matte = Some(Matte {
                source,
                mode: MatteMode::Alpha,
            });
        }
        Ok(())
    });
    app(&mut h).state.selection = vec![first, second];
    h.run_idle();
    run(&mut h, Command::MatteLumaInverted);
    for id in [first, second] {
        assert_eq!(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .effects
                .matte
                .unwrap()
                .mode,
            MatteMode::LumaInverted
        );
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    for id in [first, second] {
        assert_eq!(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .effects
                .matte
                .unwrap()
                .mode,
            MatteMode::Alpha
        );
    }
    app(&mut h).state.selection = vec![first];
    let at = app(&mut h).project().timeline.find(first).unwrap();
    app(&mut h).edit("Lock fixture", |p| {
        p.timeline.tracks[at.track].locked = true;
        Ok(())
    });
    assert!(!Command::DrawPath.enabled(app(&mut h)));
    assert!(!Command::ClearMatte.enabled(app(&mut h)));
    let before = app(&mut h).project().clone();
    let ctx = h.ctx.clone();
    Command::ClearMatte.execute(app(&mut h), &ctx);
    assert_eq!(
        app(&mut h).project(),
        &before,
        "disabled palette commands cannot mutate a locked target"
    );

    run(&mut h, Command::ProjectProperties);
    assert!(app(&mut h).state.selection.is_empty());
    assert!(app(&mut h).settings.show_properties);
    library_flow(&mut h);
    run(&mut h, Command::Shortcuts);
    assert!(app(&mut h).state.shortcuts.open);
}

fn library_flow(h: &mut Harness<'static, Option<EditorApp>>) {
    use ct_app::asset_library::AssetLibrary;
    use ct_app::palette_commands::ContextCommand as Command;
    use ct_app::ui::library::LibraryCommand;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("palette-library-{stamp}"));
    app(h).state.library.root = Some(root.clone());
    app(h).state.library.refresh();
    run(h, Command::Library(LibraryCommand::SaveTemplate));
    assert!(
        !app(h).state.library.is_saving(),
        "the command requests the missing name before writing"
    );
    h.get_by_label("Library asset name")
        .type_text("Palette template");
    h.run_idle();
    run(h, Command::Library(LibraryCommand::SaveTemplate));
    run_until(h, |a| !a.state.library.is_saving());
    let store = AssetLibrary::new(root);
    assert_eq!(store.scan().unwrap().entries.len(), 1);
    h.run_idle();
    run(h, Command::Library(LibraryCommand::Remove));
    assert!(
        store.scan().unwrap().entries.is_empty(),
        "removal uses the existing recoverable archive"
    );
}

fn run(
    h: &mut Harness<'static, Option<EditorApp>>,
    command: ct_app::palette_commands::ContextCommand,
) {
    app(h).state.run(Action::CommandPalette);
    h.run_idle();
    app(h).state.palette.as_mut().unwrap().query = command.label();
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
}
