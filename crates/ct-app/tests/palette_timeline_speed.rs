//! Independent inventory of existing visible timeline/speed operations. These
//! references use the old public API so missing commands fail at runtime.

use ct_app::EditorApp;
use ct_app::actions::Action;
use ct_app::palette_commands;
use ct_app::scoped_editor::ScopedEditor;
use ct_app::settings::Settings;
use ct_app::ui::{speed, timeline::audio};
use ct_i18n::{Language, tr};
use ct_model::{Clip, ClipId, ClipSource, MediaId, Project, Speed, Time};

fn english() {
    ct_i18n::set_language(Language::English);
}

fn named(category: &str, name: String) -> String {
    ct_i18n::tr!(
        "palette-named-command",
        category = tr(category),
        name = name
    )
}

fn require_named_commands(expected: &[String]) {
    let available: Vec<_> = palette_commands::all()
        .into_iter()
        .map(|command| command.label())
        .collect();
    let missing: Vec<_> = expected
        .iter()
        .filter(|label| !available.contains(label))
        .collect();
    assert!(
        missing.is_empty(),
        "visible operations missing from named palette commands: {missing:?}"
    );
    for label in expected {
        assert!(
            palette_commands::matches(label)
                .iter()
                .any(|command| command.label() == *label),
            "registered command is not discoverable by its full localized label: {label}"
        );
    }
}

#[test]
fn timeline_toolbar_and_track_context_operations_are_named_commands() {
    english();
    // Listed independently from timeline.rs toolbar/header/context controls.
    require_named_commands(&[
        tr("timeline-snapping"),
        tr("timeline-lock-track"),
        tr("timeline-hide-track"),
        tr("timeline-mute-track"),
        tr("timeline-magnetic"),
        tr("timeline-insert-track-above"),
        tr("timeline-insert-track-below"),
        tr("timeline-remove-track"),
        // The existing clip audio preset has a different, qualified name. This
        // is the track-header operation, acting on the focused track.
        tr("timeline-ducking"),
    ]);
}

#[test]
fn the_explicit_audio_point_operation_is_discoverable() {
    english();
    require_named_commands(&[tr("audio-remove-point")]);
}

#[test]
fn named_clip_speed_presets_and_custom_editor_match_the_existing_controls() {
    english();
    // Literal factors intentionally do not iterate a future command registry.
    let mut expected: Vec<_> = [0.25, 0.5, 1.0, 1.5, 2.0, 4.0, 8.0]
        .into_iter()
        .map(|factor| named("prop-speed", speed::chip_label(Speed::from_factor(factor))))
        .collect();
    expected.push(named("prop-speed", tr("speed-custom")));
    require_named_commands(&expected);
}

#[test]
fn the_four_existing_range_speed_choices_are_discoverable() {
    english();
    let mut expected: Vec<_> = [2_i64, 4, 8]
        .into_iter()
        .map(|factor| {
            named(
                "speed-of-range",
                ct_i18n::tr!("speed-range-faster", factor = factor),
            )
        })
        .collect();
    expected.push(named(
        "speed-of-range",
        ct_i18n::tr!("speed-range-slower", factor = 2_i64),
    ));
    require_named_commands(&expected);
}

#[test]
fn existing_still_length_presets_and_silence_audio_are_named_operations() {
    english();
    let mut expected: Vec<_> = [1, 2, 3, 5]
        .into_iter()
        .map(|seconds| named("prop-freeze", format!("{seconds} s")))
        .collect();
    expected.push(named("prop-speed", tr("speed-silence-audio")));
    require_named_commands(&expected);
}

fn app() -> (egui::Context, EditorApp) {
    let ctx = egui::Context::default();
    let app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    (ctx, app)
}

fn sound() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: None,
            audio_stream: Some(0),
        },
        Time::ZERO,
        Some(Time::from_seconds(3.0)),
    )
}

fn with_point(locked: bool) -> (egui::Context, EditorApp, ClipId) {
    let (ctx, mut app) = app();
    let mut project = Project::default();
    let mut clip = sound();
    clip.audio.volume.set_at(Time::from_seconds(0.5), 0.4, true);
    clip.audio.volume.set_at(Time::from_seconds(1.5), 0.8, true);
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.tracks[0].locked = locked;
    app.doc.editor = ScopedEditor::new(project);
    app.state.selection = vec![id];
    app.state.timeline.envelope.selected = Some((id, 1));
    (ctx, app, id)
}

#[test]
fn selected_audio_point_removal_does_not_mutate_a_locally_locked_track() {
    let (_, mut app, _) = with_point(true);
    let before = app.project().clone();
    audio::remove_selected_point(&mut app);
    assert_eq!(
        app.project(),
        &before,
        "a stale point selection must not bypass the local track lock"
    );
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn delete_key_cannot_remove_a_selected_point_after_its_track_is_locked() {
    let (ctx, mut app, id) = with_point(true);
    let before = app.project().clone();
    palette_commands::Command::Action(Action::Delete).execute(&mut app, &ctx);
    assert_eq!(app.project(), &before);
    assert!(
        app.project().timeline.clip(id).is_some(),
        "blocked point removal must not fall through to deleting its clip"
    );
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn unlocked_audio_point_removal_is_one_undo_without_deleting_the_clip() {
    let (_, mut app, id) = with_point(false);
    let before = app.project().clone();
    assert!(audio::remove_selected_point(&mut app));
    let clip = app.project().timeline.clip(id).unwrap();
    assert_eq!(clip.audio.volume.keyframes.len(), 1);
    assert_eq!(clip.audio.volume.keyframes[0].time, Time::from_seconds(0.5));
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn speed_eligibility_rejects_an_explicitly_linked_locked_partner() {
    let (_, mut app) = app();
    let mut project = Project::default();
    let a = project.timeline.insert_clip(0, sound()).unwrap();
    let b = project.timeline.insert_clip(1, sound()).unwrap();
    project.timeline.link_clips(&[a, b]).unwrap();
    project.timeline.tracks[1].locked = true;
    app.doc.editor = ScopedEditor::new(project);
    app.state.selection = vec![a];
    assert!(speed::with_partners(&app.project().timeline, &[a]).contains(&b));
    assert!(
        !speed::can_change_speed(&app, false),
        "enabled state must preserve the whole atomic partner group"
    );
    let before = app.project().clone();
    speed::set_speed(&mut app, Speed::from_factor(2.0));
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn preexisting_track_settings_and_relative_speed_actions_remain_registered() {
    english();
    let all = palette_commands::all();
    for action in [
        Action::TrackSettings,
        Action::AddTrack,
        Action::SpeedUp,
        Action::SlowDown,
        Action::NormalSpeed,
    ] {
        assert!(all.contains(&palette_commands::Command::Action(action)));
    }
}
