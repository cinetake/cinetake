use super::*;
use crate::composition_levels::{Status, commands::Command};

#[test]
fn stale_layout_candidate_requires_explicit_refresh_at_its_own_time() {
    let ctx = Context::default();
    let mut app =
        EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || None);
    let screen = app
        .add_annotation(
            ct_model::Annotation::audio_level_bars(),
            Some(0),
            Time::ZERO,
        )
        .unwrap();
    app.state.playhead = Time::from_millis(100);
    open(&mut app, screen, None);
    let mut state = app.state.quick_layout.take().unwrap();
    let initial_stamp = state.audio_stamp;
    assert_eq!(state.time, Time::from_millis(100));
    // The main canvas may display a different time while the candidate retains
    // its captured still. A same-time ready status must not be borrowed from it.
    app.state.playhead = Time::from_millis(200);
    ctx.run_ui(Default::default(), |ui| preview(ui, &mut app, &mut state))
        .textures_delta
        .clear();
    assert_eq!(state.time, Time::from_millis(100));
    assert!(!state.level_stale);
    app.refresh_audio_levels();
    assert_ne!(app.composition_levels.stamp(), initial_stamp);
    ctx.run_ui(Default::default(), |ui| preview(ui, &mut app, &mut state))
        .textures_delta
        .clear();
    assert!(state.level_stale);
    assert_eq!(
        app.composition_levels
            .candidate_status(&ctx, state.audio_stamp, state.time),
        Status::Stale
    );
    app.state.quick_layout = Some(state);
    let history = (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    );
    Command::RefreshLayout.execute(&mut app);
    let state = app.state.quick_layout.as_ref().unwrap();
    assert!(!state.level_stale);
    assert_eq!(state.time, Time::from_millis(200));
    assert_eq!(state.audio_stamp, app.composition_levels.stamp());
    assert_eq!(
        history,
        (
            app.doc.editor.undo_id(),
            app.doc.editor.revision(),
            app.doc.is_dirty()
        )
    );
}
