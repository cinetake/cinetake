//! Global annotation presets have no ownership of a destination timeline's IDs.

use ct_app::EditorApp;
use ct_app::document::Document;
use ct_app::palette_commands::Entry;
use ct_app::settings::Settings;
use ct_app::ui::annotations::commands::{Command, FavoriteCommand};
use ct_model::annotation::AudioVisualizerSource as Source;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Project, Time};
use std::sync::Mutex;

static LANGUAGE: Mutex<()> = Mutex::new(());

fn app(settings: Settings) -> (egui::Context, EditorApp) {
    let ctx = egui::Context::default();
    // No output device, persistent settings path, recovery scan or native window.
    let app = EditorApp::new_without_playback(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..settings
        },
        None,
        None,
    );
    (ctx, app)
}

fn annotation(app: &EditorApp, id: ClipId) -> &Annotation {
    match &app.project().timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => annotation,
        _ => panic!("expected annotation"),
    }
}

fn loaded_annotation(app: &mut EditorApp, annotation: Annotation) -> ClipId {
    let mut project = Project::default();
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    app.state.selection = vec![id];
    id
}

#[test]
fn saving_bound_favorite_removes_only_the_portable_copy_reference() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    for constructor in [
        Annotation::audio_level_bars,
        Annotation::audio_waveform,
        Annotation::audio_spectrum,
    ] {
        let (_, mut app) = app(Settings::default());
        let mut value = constructor();
        value.audio_source = Source::TrackPreMaster(app.project().timeline.tracks[1].id);
        let id = loaded_annotation(&mut app, value.clone());
        let original = app.project().clone();
        let history = app.doc.editor.undo_id();
        assert!(Command::SaveFavorite.enabled(&app));
        Command::SaveFavorite.execute(&mut app);
        let mut portable = value.clone();
        portable.audio_source = Source::Unbound;
        assert_eq!(app.settings.favorite_annotations, vec![portable]);
        assert_eq!(annotation(&app, id), &value);
        assert_eq!(app.project(), &original);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert!(!app.doc.editor.can_undo());
        let settings = serde_json::to_string(&app.settings).unwrap();
        assert!(!settings.contains("TrackPreMaster"));
    }
}

#[test]
fn legacy_favorite_palette_command_cannot_bind_a_matching_destination_track_number() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    let target = Project::default().timeline.tracks[1].id;
    let mut old = Annotation::audio_spectrum();
    old.audio_source = Source::TrackPreMaster(target);
    let original_settings = Settings {
        favorite_annotations: vec![old.clone()],
        ..Settings::default()
    };
    // A previously saved global favorite is loaded in memory, with no migration
    // or trusted origin. Its target number happens to exist in this new project.
    let settings: Settings =
        serde_json::from_str(&serde_json::to_string(&original_settings).unwrap()).unwrap();
    let (ctx, mut app) = app(settings);
    assert_eq!(app.project().timeline.tracks[1].id, target);
    let before = app.project().clone();
    let command = Entry::Favorite(FavoriteCommand::for_index(&app, 0, false).unwrap());
    assert!(command.enabled(&app));
    command.execute(&mut app, &ctx);
    let id = app.state.selection[0];
    assert_eq!(annotation(&app, id).audio_source, Source::Unbound);
    assert_eq!(
        app.settings.favorite_annotations,
        vec![old],
        "consumption need not rewrite previously saved global settings"
    );
    let after = app.project().clone();
    after.timeline.validate().unwrap();
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.project(), &after);
}

#[test]
fn public_annotation_insertion_clears_unproven_source_for_drawer_and_drop_callers() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    for constructor in [
        Annotation::audio_level_bars,
        Annotation::audio_waveform,
        Annotation::audio_spectrum,
    ] {
        let (_, mut app) = app(Settings::default());
        let mut value = constructor();
        value.audio_source = Source::TrackPreMaster(app.project().timeline.tracks[1].id);
        let before = app.project().clone();
        let id = app
            .add_annotation(value.clone(), Some(0), Time::ZERO)
            .unwrap();
        let mut expected = value;
        expected.audio_source = Source::Unbound;
        assert_eq!(annotation(&app, id), &expected);
        assert_eq!(app.project().required_version(), 15);
        app.project().timeline.validate().unwrap();
        assert!(app.doc.editor.undo());
        assert_eq!(app.project(), &before);
        assert!(!app.doc.editor.can_undo());
    }
}

#[test]
fn composition_unbound_and_intentional_live_edits_keep_their_existing_semantics() {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    for source in [Source::Composition, Source::Unbound] {
        let (_, mut app) = app(Settings::default());
        let mut value = Annotation::audio_waveform();
        value.audio_source = source;
        let id = app.add_annotation(value.clone(), None, Time::ZERO).unwrap();
        assert_eq!(annotation(&app, id), &value);
        Command::SaveFavorite.execute(&mut app);
        assert_eq!(app.settings.favorite_annotations, vec![value]);
    }
    let (_, mut app) = app(Settings::default());
    let mut value = Annotation::audio_spectrum();
    value.audio_source = Source::TrackPreMaster(app.project().timeline.tracks[1].id);
    let id = loaded_annotation(&mut app, value.clone());
    let original = app.project().clone();
    for width in [480.0, 520.0] {
        app.edit_clip_live("Resize annotation", id, |clip| {
            let ClipSource::Annotation(annotation) = &mut clip.source else {
                panic!("annotation")
            };
            annotation.size[0] = width;
        });
    }
    app.finish_live_edit();
    assert_eq!(annotation(&app, id).audio_source, value.audio_source);
    assert_eq!(annotation(&app, id).size[0], 520.0);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &original);
    assert!(!app.doc.editor.can_undo());
}
