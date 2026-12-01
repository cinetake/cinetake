use super::*;

pub fn flow() {
    use ct_app::ui::{cursor_edit, tools::Tool};
    use ct_model::Time;
    use ct_model::cursor::{CursorImage, CursorRecord, CursorWriter};
    use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};
    let recording = generate_fixture(
        "cursor-edit-recording.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x153048:s=640x360:r=10:d=3",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            "title=Screen",
        ],
    );
    let image = generate_fixture(
        "cursor-edit-pointer.png",
        &["-f", "lavfi", "-i", "color=white:s=16x16", "-frames:v", "1"],
    );
    let sidecar = recording.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    writer
        .image(
            1,
            &CursorImage {
                width: 6,
                height: 6,
                hotspot: [0, 0],
                rgba: vec![255; 6 * 6 * 4],
            },
        )
        .unwrap();
    for (seconds, x, y) in [(0.0, 80.0, 100.0), (1.0, 320.0, 220.0), (2.0, 560.0, 100.0)] {
        writer
            .write(&CursorRecord::Move {
                t: Time::from_seconds(seconds),
                x,
                y,
                image: 1,
                visible: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let original_bytes = std::fs::read(&sidecar).unwrap();
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![recording]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.root_project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    assert_eq!(
        app(&mut h).project().media[0].cursor.as_ref(),
        Some(&sidecar)
    );
    let id = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).edit("Cursor canvas fixture", |p| {
        p.settings.canvas = [640, 360];
        Ok(())
    });
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.active_tool = Tool::Cursor;
    app(&mut h).settings.show_tools = true;
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Cursor image")
        .click();
    h.run_idle();
    h.get_by_label("Ring pointer").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .replacement,
        Some(CursorReplacement::BuiltIn(BuiltInCursor::Ring))
    );
    cursor_edit::set_replacement(
        app(&mut h),
        Some(CursorReplacement::Custom {
            path: image.clone(),
            hotspot: [0.0, 0.0],
        }),
    );
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let from = h.get_by_label("Hotspot X").rect().center();
    drag_between(&mut h, from, from + egui::vec2(25.0, 0.0));
    h.run_idle();
    assert_ne!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "one hotspot gesture is one undo"
    );
    h.get_by_label("Edit cursor path").click();
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let from = h.get_by_label("Cursor handle at 1.000 s").rect().center();
    drag_between(&mut h, from, from + egui::vec2(35.0, -25.0));
    h.run_idle();
    let moved = app(&mut h).root_project().clone();
    assert_ne!(moved, before);
    assert_eq!(moved.timeline.clip(id).unwrap().cursor.path.points.len(), 1);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "one canvas gesture is one undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &moved);
    h.get_by_label("Delete cursor point").scroll_to_me();
    h.run_idle();
    h.get_by_label("Delete cursor point").click();
    h.run_idle();
    let raw = ct_model::cursor::CursorTrack::load(&sidecar).unwrap();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .path
            .control_points(&raw)
            .len(),
        2
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &moved);
    h.get_by_label("Point at 0.000 s").scroll_to_me();
    h.run_idle();
    h.get_by_label("Point at 0.000 s").click();
    h.run_idle();
    h.get_by_label("Start segment here").scroll_to_me();
    h.run_idle();
    h.get_by_label("Start segment here").click();
    h.run_idle();
    h.get_by_label("Point at 2.000 s").scroll_to_me();
    h.run_idle();
    h.get_by_label("Point at 2.000 s").click();
    h.run_idle();
    h.get_by_label("Straighten to selected point")
        .scroll_to_me();
    h.run_idle();
    h.get_by_label("Straighten to selected point").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .path
            .control_points(&raw)
            .len(),
        2
    );
    let straight = app(&mut h).root_project().clone();
    h.get_by_label("Reset cursor path").scroll_to_me();
    h.run_idle();
    h.get_by_label("Reset cursor path").click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .path
            .is_empty()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &straight);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Cursor image")
        .scroll_to_me();
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10c-cursor-edit-{suffix}"));
    }
    assert_eq!(std::fs::read(&sidecar).unwrap(), original_bytes);
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    cursor_edit::set_replacement(
        app(&mut h),
        Some(CursorReplacement::Custom {
            path: image.with_file_name("missing-cursor-image.png"),
            hotspot: [0.0, 0.0],
        }),
    );
    h.run_idle();
    h.get_by_label("Cursor image unavailable. The recorded shape is used.");
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(app(&mut h).state.canvas.cursor_edit.is_none());
}
