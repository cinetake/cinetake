//! Identity, atomicity and history checks independent of palette filtering.
use ct_app::ui::{
    cursor_effects::{ClickFeedback, Command as Cursor},
    speed::commands::Command as SpeedCommand,
    timeline::commands::{Command as TrackCommand, TrackTarget},
};
use ct_app::{EditorApp, document::Document, scoped_editor::ScopedEditor, settings::Settings};
use ct_model::{Clip, ClipSource, Group, MediaId, Project, Speed, Time, Timeline};

fn app(project: Project) -> (egui::Context, EditorApp) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(&ctx, Settings::default(), None, None);
    app.doc.editor = ScopedEditor::new(project);
    (ctx, app)
}
fn sound() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(8.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: None,
            audio_stream: Some(0),
        },
        Time::ZERO,
        Some(Time::from_seconds(8.0)),
    )
}

#[test]
fn queued_track_target_survives_row_reordering_and_is_one_undo() {
    let (_, mut app) = app(Project::default());
    let target = TrackTarget::at(&app, 0).unwrap();
    let id = app.project().timeline.tracks[0].id;
    app.edit("Reorder fixture", |p| {
        p.timeline.tracks.swap(0, 1);
        Ok(())
    });
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    TrackCommand::Muted.execute_at(&mut app, &target);
    assert!(
        app.project()
            .timeline
            .tracks
            .iter()
            .find(|track| track.id == id)
            .unwrap()
            .muted
    );
    assert_eq!(app.state.focused_track, 1);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn stale_track_target_never_edits_a_replacement_document_or_row() {
    let (_, mut app) = app(Project::default());
    let target = TrackTarget::at(&app, 0).unwrap();
    let mut next = app.project().clone();
    next.timeline.remove_track(0).unwrap();
    next.timeline.add_track(0);
    app.doc.editor = ScopedEditor::new(next);
    let before = app.project().clone();
    TrackCommand::Lock.execute_at(&mut app, &target);
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    // Copying the same serialized track IDs into another document is still stale.
    let target = TrackTarget::at(&app, 0).unwrap();
    app.doc = Document::new(app.project().clone(), None);
    let before = app.project().clone();
    TrackCommand::Lock.execute_at(&mut app, &target);
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn track_target_rejects_an_identifier_reused_after_undo_and_branching() {
    let (_, mut app) = app(Project::default());
    app.edit("Add temporary row", |project| {
        project.timeline.add_track(0);
        Ok(())
    })
    .unwrap();
    let target = TrackTarget::at(&app, 0).unwrap();
    let id = app.project().timeline.tracks[0].id;
    assert!(app.doc.editor.undo());
    app.edit("Add replacement row", |project| {
        project.timeline.add_track(0);
        Ok(())
    })
    .unwrap();
    assert_eq!(
        app.project().timeline.tracks[0].id,
        id,
        "fixture must exercise recycled model identifiers"
    );
    let before = app.project().clone();
    let history = app.doc.editor.undo_id();
    assert!(
        !TrackCommand::Muted.enabled_at(&app, &target),
        "a removed track target must not bind a replacement row after undo"
    );
    TrackCommand::Muted.execute_at(&mut app, &target);
    TrackCommand::DuckingSettings.execute_at(&mut app, &target);
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(app.state.timeline.ducking_editor.is_none());
}

#[test]
fn target_scope_and_ancestor_lock_are_checked_at_execution() {
    let mut project = Project::default();
    let mut child = Timeline::with_tracks(2);
    let id = child.insert_clip(0, sound()).unwrap();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(8.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(8.0)),
            ),
        )
        .unwrap();
    project.timeline.validate().unwrap();
    let (ctx, mut app) = app(project);
    let parent_target = TrackTarget::at(&app, 0).unwrap();
    assert!(app.doc.editor.focus(vec![group]));
    let child_target = TrackTarget::at(&app, 0).unwrap();
    let before = app.project().clone();
    TrackCommand::Muted.execute_at(&mut app, &parent_target);
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.focus(Vec::new()));
    app.edit("Lock parent", |p| {
        p.timeline.tracks[0].locked = true;
        Ok(())
    })
    .expect("valid parent lock fixture");
    assert!(app.doc.editor.focus(vec![group]));
    assert!(app.is_focused_scope_locked());
    app.state.selection = vec![id];
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    for command in [
        TrackCommand::Lock,
        TrackCommand::Hidden,
        TrackCommand::Muted,
        TrackCommand::Magnetic,
        TrackCommand::InsertAbove,
        TrackCommand::InsertBelow,
        TrackCommand::Ducking,
    ] {
        assert!(!command.enabled_at(&app, &child_target));
        command.execute_at(&mut app, &child_target);
    }
    assert!(!SpeedCommand::Double.enabled(&app));
    SpeedCommand::Double.execute(&mut app, &ctx);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    // Read-only openers remain usable without creating history.
    assert!(TrackCommand::DuckingSettings.enabled_at(&app, &child_target));
    TrackCommand::DuckingSettings.execute_at(&mut app, &child_target);
    assert!(app.state.timeline.ducking_editor.is_some());
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn track_structure_targets_the_original_track_and_requires_an_empty_unlocked_row() {
    let (ctx, mut app) = app(Project::default());
    let target = TrackTarget::at(&app, 0).unwrap();
    TrackCommand::InsertBelow.execute_at(&mut app, &target);
    assert_eq!(target.resolve(&app), Some(1));
    assert_eq!(app.state.focused_track, 1);
    TrackCommand::Lock.execute_at(&mut app, &target);
    assert!(!TrackCommand::Remove.enabled_at(&app, &target));
    assert!(!TrackCommand::Magnetic.enabled_at(&app, &target));
    // Presentation and mixing controls can still be changed on a locally locked track.
    TrackCommand::Muted.execute_at(&mut app, &target);
    assert!(app.project().timeline.tracks[1].muted);
    TrackCommand::Lock.execute_at(&mut app, &target);
    TrackCommand::Remove.execute_at(&mut app, &target);
    assert!(target.resolve(&app).is_none());
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    let snapping = app.state.timeline.snapping;
    TrackCommand::Snapping.execute(&mut app, &ctx);
    assert_eq!(app.state.timeline.snapping, !snapping);
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn named_speed_and_silence_validate_the_complete_linked_group_atomically() {
    let mut project = Project::default();
    let a = project.timeline.insert_clip(0, sound()).unwrap();
    let b = project.timeline.insert_clip(1, sound()).unwrap();
    project.timeline.link_clips(&[a, b]).unwrap();
    project.timeline.tracks[1].locked = true;
    let (ctx, mut app) = app(project);
    app.state.selection = vec![a];
    let before = app.project().clone();
    for command in [SpeedCommand::Double, SpeedCommand::Silence] {
        assert!(!command.enabled(&app));
        command.execute(&mut app, &ctx);
    }
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    let mut unlocked = app.project().clone();
    unlocked.timeline.tracks[1].locked = false;
    app.doc.editor = ScopedEditor::new(unlocked);
    let before = app.project().clone();
    SpeedCommand::Double.execute(&mut app, &ctx);
    for id in [a, b] {
        assert_eq!(
            app.project().timeline.clip(id).unwrap().speed,
            Speed::from_factor(2.0)
        );
    }
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    SpeedCommand::Silence.execute(&mut app, &ctx);
    for id in [a, b] {
        assert_eq!(
            app.project().timeline.clip(id).unwrap().audio.volume.value,
            0.0
        );
    }
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn range_commands_preserve_the_range_history_and_reject_locked_linked_members() {
    use ct_app::{actions::Action, palette_commands::Command};
    let mut project = Project::default();
    let a = project.timeline.insert_clip(0, sound()).unwrap();
    let b = project.timeline.insert_clip(1, sound()).unwrap();
    project.timeline.link_clips(&[a, b]).unwrap();
    let (ctx, mut app) = app(project);
    let range = (Time::from_seconds(2.0), Time::from_seconds(6.0));
    app.state.timeline.range = Some(range);
    let before = app.project().clone();
    SpeedCommand::RangeDouble.execute(&mut app, &ctx);
    let changed = app.project().clone();
    let after = (range.0, Time::from_seconds(4.0));
    assert_ne!(changed, before);
    assert_eq!(app.state.timeline.range, Some(after));
    Command::Action(Action::Undo).execute(&mut app, &ctx);
    assert_eq!(app.project(), &before);
    assert_eq!(app.state.timeline.range, Some(range));
    assert!(!app.doc.editor.can_undo());
    Command::Action(Action::Redo).execute(&mut app, &ctx);
    assert_eq!(app.project(), &changed);
    assert_eq!(app.state.timeline.range, Some(after));
    let mut locked = before;
    locked.timeline.tracks[1].locked = true;
    app.doc.editor = ScopedEditor::new(locked);
    let before = app.project().clone();
    assert!(!SpeedCommand::RangeDouble.enabled(&app));
    SpeedCommand::RangeDouble.execute(&mut app, &ctx);
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn still_length_and_custom_opener_have_separate_history_contracts() {
    let mut project = Project::default();
    let mut clip = sound();
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    clip.speed = Speed::STILL;
    let id = project.timeline.insert_clip(0, clip).unwrap();
    let (ctx, mut app) = app(project);
    app.state.selection = vec![id];
    assert!(!SpeedCommand::Custom.enabled(&app));
    let before = app.project().clone();
    SpeedCommand::StillThree.execute(&mut app, &ctx);
    assert_eq!(
        app.project().timeline.clip(id).unwrap().duration,
        Time::from_seconds(3.0)
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    let mut moving = before;
    let r = moving.timeline.find(id).unwrap();
    moving.timeline.tracks[r.track].clips[r.index].speed = Speed::NORMAL;
    app.doc.editor = ScopedEditor::new(moving);
    SpeedCommand::Custom.execute(&mut app, &ctx);
    assert!(app.settings.show_properties);
    assert!(app.state.speed.focus_speed);
    assert!(!app.doc.editor.can_undo());
}

fn cursor_project() -> (Project, ct_model::ClipId) {
    let mut project = Project::default();
    project.media.push(ct_model::MediaItem {
        id: MediaId(1),
        path: "recording.mkv".into(),
        name: "Recording".into(),
        cursor: Some("recording.ctcursor".into()),
        info: ct_model::MediaInfo {
            duration: Time::from_seconds(8.0),
            container: "matroska".into(),
            file_size: 0,
            is_still_image: false,
            audio: Vec::new(),
            video: vec![ct_model::VideoStreamInfo {
                index: 0,
                width: 640,
                height: 360,
                frame_rate: None,
                codec: "ffv1".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: Some("Screen".into()),
            }],
        },
        provenance: None,
    });
    let mut clip = sound();
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    };
    let id = project.timeline.insert_clip(0, clip).unwrap();
    (project, id)
}

#[test]
fn cursor_preset_reset_and_style_enable_semantics_remain_distinct() {
    use ct_model::cursor_effects::{ClickRings, ClickSound, ClickStyle};
    let (mut project, id) = cursor_project();
    let r = project.timeline.find(id).unwrap();
    project.timeline.tracks[r.track].clips[r.index]
        .cursor
        .clicks = Some(ClickRings {
        radius: 117.0,
        ..Default::default()
    });
    project.timeline.tracks[r.track].clips[r.index]
        .cursor
        .click_sound = Some(ClickSound { volume: 0.3 });
    let (ctx, mut app) = app(project);
    app.state.selection = vec![id];
    Cursor::Feedback(ClickFeedback::Target).execute(&mut app, &ctx);
    let clicks = app
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .cursor
        .clicks
        .unwrap();
    assert_eq!(clicks.radius, 117.0);
    assert_eq!(clicks.style, ClickStyle::Target);
    Cursor::Feedback(ClickFeedback::SoundOn).execute(&mut app, &ctx);
    assert_eq!(
        app.project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .click_sound
            .unwrap()
            .volume,
        0.3
    );
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    Cursor::Clicks.execute(&mut app, &ctx);
    assert_eq!(
        app.project().timeline.clip(id).unwrap().cursor.clicks,
        Some(ClickRings::default())
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    Cursor::Sound.execute(&mut app, &ctx);
    assert_eq!(
        app.project().timeline.clip(id).unwrap().cursor.click_sound,
        Some(ClickSound::default())
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn cursor_lifecycle_ignores_locked_or_audio_only_selected_clips() {
    let (mut project, id) = cursor_project();
    let audio = project.timeline.insert_clip(1, sound()).unwrap();
    let (ctx, mut app) = app(project);
    app.state.selection = vec![id, audio];
    let before = app.project().clone();
    Cursor::Highlight.execute(&mut app, &ctx);
    assert!(
        app.project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .highlight
            .is_some()
    );
    assert!(
        app.project()
            .timeline
            .clip(audio)
            .unwrap()
            .cursor
            .highlight
            .is_none()
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
    let mut locked = app.project().clone();
    locked.timeline.tracks[0].locked = true;
    app.doc.editor = ScopedEditor::new(locked);
    assert!(!Cursor::Highlight.enabled(&app));
    let before = app.project().clone();
    for command in Cursor::ALL {
        command.execute(&mut app, &ctx);
    }
    assert_eq!(app.project(), &before);
    assert!(!app.doc.editor.can_undo());
}
