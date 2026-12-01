//! Real controls and named commands produce the same model and one undo step.
use super::*;

fn choose(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
    app(h).state.run(Action::CommandPalette);
    h.run_idle();
    h.event(egui::Event::Text(label.to_owned()));
    h.run_idle();
    super::palette_canvas_media::palette_row(h, label).scroll_to_me();
    h.run_idle();
    super::palette_canvas_media::palette_row(h, label).click();
    h.run_idle();
    assert!(app(h).state.palette.is_none());
}

fn undo(
    h: &mut Harness<'static, Option<EditorApp>>,
    before: &ct_model::Project,
    history: Option<u64>,
) {
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(h).root_project(), before);
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

pub fn flow() {
    use ct_app::ui::{
        cursor_effects::Command as Cursor, speed::commands::Command as SpeedCommand,
        timeline::commands::Command as TrackCommand, tools::Tool,
    };
    use ct_model::{
        Time,
        cursor::{CursorRecord, CursorWriter},
    };
    let recording = generate_fixture(
        "block3c-palette-speed.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x244b66:s=640x360:r=10:d=8",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            "title=Screen",
        ],
    );
    let sidecar = recording.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    writer
        .write(&CursorRecord::Move {
            t: Time::ZERO,
            x: 320.0,
            y: 180.0,
            image: 0,
            visible: true,
        })
        .unwrap();
    writer.flush().unwrap();
    drop(writer);
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![recording.clone()]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    let id = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).settings.show_properties = true;
    app(&mut h).settings.show_tools = false;
    h.run_idle();

    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    h.get_by_label("2×").scroll_to_me();
    h.run_idle();
    h.get_by_label("2×").click();
    h.run_idle();
    let sped = app(&mut h).root_project().clone();
    assert_eq!(
        sped.timeline.clip(id).unwrap().speed,
        ct_model::Speed::from_factor(2.0)
    );
    undo(&mut h, &before, history);
    choose(&mut h, &SpeedCommand::Double.label());
    assert_eq!(app(&mut h).root_project(), &sped);
    undo(&mut h, &before, history);

    h.get_all_by_label(&ct_i18n::tr("timeline-mute-track"))
        .next()
        .unwrap()
        .click();
    h.run_idle();
    let muted = app(&mut h).root_project().clone();
    assert_eq!(
        muted
            .timeline
            .tracks
            .iter()
            .filter(|track| track.muted)
            .count(),
        1
    );
    undo(&mut h, &before, history);
    choose(&mut h, &TrackCommand::Muted.label());
    assert_eq!(app(&mut h).root_project(), &muted);
    undo(&mut h, &before, history);

    app(&mut h).settings.show_properties = false;
    app(&mut h).settings.show_tools = true;
    app(&mut h).state.active_tool = Tool::Cursor;
    h.run_idle();
    h.get_by_label(&ct_i18n::tr("cursor-highlight")).click();
    h.run_idle();
    let highlighted = app(&mut h).root_project().clone();
    assert!(
        highlighted
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .highlight
            .is_some()
    );
    undo(&mut h, &before, history);
    choose(&mut h, &Cursor::Highlight.label());
    assert_eq!(app(&mut h).root_project(), &highlighted);
    undo(&mut h, &before, history);
    choose(&mut h, &Cursor::Highlight.label());
    choose(&mut h, &Cursor::RemoveHighlight.label());
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .highlight
            .is_none()
    );

    let ctx = h.ctx.clone();
    TrackCommand::Ducking.execute(app(&mut h), &ctx);
    h.run_idle();
    let focused_track = app(&mut h).state.focused_track;
    assert!(
        app(&mut h).project().timeline.tracks[focused_track]
            .ducking
            .is_some()
    );

    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        app(&mut h).state.run(Action::CommandPalette);
        h.run_idle();
        h.event(egui::Event::Text(ct_i18n::tr("prop-speed")));
        h.run_idle();
        assert!(h.get_all_by_label(&SpeedCommand::Double.label()).count() > 0);
        screenshot(&mut h, &format!("block3c-palette-speed-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
        let ctx = h.ctx.clone();
        TrackCommand::DuckingSettings.execute(app(&mut h), &ctx);
        h.run_idle();
        assert!(app(&mut h).state.timeline.ducking_editor.is_some());
        screenshot(&mut h, &format!("block3c-track-ducking-{suffix}"));
        app(&mut h).state.timeline.ducking_editor = None;
        h.run_idle();
    }
    drop(h);
    std::fs::remove_file(recording).unwrap();
    std::fs::remove_file(sidecar).unwrap();
}
