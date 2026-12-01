use super::*;
use ct_engine::preview_sources::PreviewSources;

use crate::ffmpeg_tools;
#[path = "proxy_fixture.rs"]
mod fixture;

#[test]
fn captured_video_time_rejects_later_main_picture_until_layout_refresh() {
    let fixture = fixture::Fixture::new();
    let ctx = Context::default();
    let (mut app, mut state, id) = fixture.app(&ctx);
    let captured = app.player.frame(id).unwrap();
    fixture::seek(&mut app, Time::from_millis(900));
    assert_ne!(
        &captured.rgba[..4],
        &app.player.frame(id).unwrap().rgba[..4]
    );
    let mut frames = video::Frames::new(&app, &state);
    assert!(
        frames.get(&app.player, id).is_none(),
        "a captured layout cannot borrow a later main frame"
    );
    assert!(frames.is_stale());
    fixture::draw(&ctx, &mut app, &mut state);
    assert!(
        state.level_stale,
        "Apply must be disabled on the actual preview path"
    );
    let history = (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    );
    app.state.quick_layout = Some(state);
    refresh(&mut app);
    let mut state = app.state.quick_layout.take().unwrap();
    assert_eq!(state.time, Time::from_millis(900));
    fixture::draw(&ctx, &mut app, &mut state);
    assert!(!state.level_stale);
    assert!(
        video::Frames::new(&app, &state)
            .get(&app.player, id)
            .is_some()
    );
    assert_eq!(
        history,
        (
            app.doc.editor.undo_id(),
            app.doc.editor.revision(),
            app.doc.is_dirty()
        )
    );
    drop(app);
    fixture.close();
}

#[test]
fn equal_document_and_explicit_source_refresh_do_not_reuse_a_captured_video_owner() {
    let fixture = fixture::Fixture::new();
    let ctx = Context::default();
    let (mut app, mut state, id) = fixture.app(&ctx);
    let project = app.project().clone();
    assert!(app.player.frames_ready());
    assert!(
        video::Frames::new(&app, &state)
            .get(&app.player, id)
            .is_some()
    );
    let previous_document = app.doc.instance_id();
    app.doc = crate::document::Document::new(project.clone(), None);
    assert_ne!(app.doc.instance_id(), previous_document);
    assert_eq!(
        app.project(),
        &project,
        "equal IDs and values are not an owner identity"
    );
    app.sync_composition_levels();
    let mut frames = video::Frames::new(&app, &state);
    assert!(frames.get(&app.player, id).is_none());
    fixture::draw(&ctx, &mut app, &mut state);
    assert!(state.level_stale);
    app.state.quick_layout = Some(state);
    refresh(&mut app);
    let mut state = app.state.quick_layout.take().unwrap();
    assert!(
        video::Frames::new(&app, &state)
            .get(&app.player, id)
            .is_some()
    );
    app.refresh_audio_levels();
    assert!(
        !app.project().uses_audio_levels(),
        "same-source refresh also owns video-only projects"
    );
    assert!(
        video::Frames::new(&app, &state)
            .get(&app.player, id)
            .is_none()
    );
    fixture::draw(&ctx, &mut app, &mut state);
    assert!(state.level_stale);
    drop(app);
    fixture.close();
}

#[test]
fn current_layout_borrows_live_proxy_toggles_and_its_own_style_changes() {
    let fixture = fixture::Fixture::new();
    let ctx = Context::default();
    let (mut app, mut state, id) = fixture.app(&ctx);
    let project = app.project().clone();
    let stamp = state.audio_stamp;
    let history = (app.doc.editor.undo_id(), app.doc.editor.revision());
    state.options.aspect = Aspect::Portrait;
    quick_layout::apply(&mut state.candidate, id, None, &state.options).unwrap();
    assert_ne!(state.candidate.settings.canvas, project.settings.canvas);
    let sources = PreviewSources::new(vec![fixture.proxy()]).unwrap();
    for (sources, width) in [
        (PreviewSources::default(), 1600),
        (sources, 1280),
        (PreviewSources::default(), 1600),
    ] {
        app.player.set_preview_sources(sources);
        fixture::settle(&mut app);
        let mut frames = video::Frames::new(&app, &state);
        let frame = frames
            .get(&app.player, id)
            .expect("matching main representation");
        assert_eq!(frame.width, width);
        assert!(!frames.is_stale());
        fixture::draw(&ctx, &mut app, &mut state);
        assert!(!state.level_stale);
        assert_eq!(app.player.position(), state.time);
        assert_eq!(app.composition_levels.stamp(), stamp);
    }
    assert_eq!(app.project(), &project);
    assert_eq!(
        history,
        (app.doc.editor.undo_id(), app.doc.editor.revision())
    );
    drop(app);
    fixture.close();
}

#[test]
fn returning_to_captured_time_waits_for_its_actual_frame_without_requiring_refresh() {
    let fixture = fixture::Fixture::new();
    let ctx = Context::default();
    let (mut app, state, id) = fixture.app(&ctx);
    fixture::seek(&mut app, Time::from_millis(900));
    assert_eq!(app.player.frame_time(id), Some(Time::from_millis(900)));
    app.state.playhead = state.time;
    app.player.seek(state.time);
    assert_eq!(app.player.position(), state.time);
    assert_eq!(app.player.frame_time(id), Some(Time::from_millis(900)));
    assert!(
        !app.player.frames_ready(),
        "the seek has not delivered its captured picture"
    );
    let mut frames = video::Frames::new(&app, &state);
    assert!(
        frames.get(&app.player, id).is_none(),
        "old picture cannot pass solely because the clock already moved"
    );
    assert!(
        !frames.is_stale(),
        "pending decoding is not a changed layout owner"
    );
    fixture::settle(&mut app);
    assert_eq!(app.player.frame_time(id), Some(state.time));
    let mut frames = video::Frames::new(&app, &state);
    assert!(frames.get(&app.player, id).is_some());
    assert!(!frames.is_stale());
    drop(app);
    fixture.close();
}
