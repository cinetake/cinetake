//! A rejected partial recording hold must not become an editor command.

use ct_app::{EditorApp, actions::Action, palette_commands::Command, settings::Settings};
use ct_model::{Clip, ClipSource, MediaId, Time, Timeline};

#[test]
fn early_camera_hold_action_preserves_the_project_selection_and_undo_history() {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let parts = app
        .edit("Recording fixture", |project| {
            project.timeline = Timeline::with_tracks(4);
            let timeline = &mut project.timeline;
            let link = Some(timeline.new_link_id());
            [
                (Some(0), None),
                (None, Some(1)),
                (None, Some(2)),
                (Some(3), None),
            ]
            .into_iter()
            .enumerate()
            .map(|(track, (video_stream, audio_stream))| {
                let duration = Time::from_seconds(if track == 3 { 2.0 } else { 4.0 });
                let mut clip = Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream,
                        audio_stream,
                    },
                    Time::ZERO,
                    Some(duration),
                );
                clip.link = link;
                timeline.insert_clip(track, clip)
            })
            .collect::<ct_model::EditResult<Vec<_>>>()
        })
        .unwrap();
    app.state.selection = vec![parts[3]];
    app.state.speed.freeze_length = Time::from_seconds(0.5);
    let before = app.project().clone();
    let selection = app.state.selection.clone();
    let undo = app.doc.editor.undo_id();
    let revision = app.doc.editor.revision();
    let action = Command::Action(Action::HoldLastFrame);
    assert!(action.enabled(&app), "the action reaches the model guard");
    action.execute(&mut app, &ctx);
    assert_eq!(
        app.project(),
        &before,
        "a refused hold changes no project data"
    );
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.doc.editor.revision(), revision);
}
