use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Clip, ClipSource, Group, Project, Time};
use egui::Context;
use serde_json::json;

fn edit(id: TrackId, millidb: i64) -> Edit {
    Edit::SetTrackGain {
        track: U64(id.0),
        gain_millidb: I64(millidb),
    }
}
fn request(operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch { operations },
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn track_gain_wire_and_local_scalar_bounds_are_exact_without_muting_or_fallback() {
    for value in [-60_000, -59_999, -6_000, 0, 12_000] {
        let wire = json!({"edit":"set_track_gain","track":"9007199254740993","gain_millidb":value.to_string()});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
        assert!(request(vec![parsed]).validate().is_ok());
    }
    for bad in [
        json!({"edit":"set_track_gain","track":"1"}),
        json!({"edit":"set_track_gain","gain_millidb":"0"}),
        json!({"edit":"set_track_gain","track":1,"gain_millidb":"0"}),
        json!({"edit":"set_track_gain","track":"01","gain_millidb":"0"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":-6000}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":-6.0}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":null}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"+1"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"-0"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"01"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"-06000"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"6e3"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"6000.0"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"9223372036854775808"}),
        json!({"edit":"set_track_gain","track":"1","gain_millidb":"0","muted":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let id = TrackId(9_007_199_254_740_993);
    for value in [i64::MIN, -60_001, 12_001, i64::MAX] {
        assert_eq!(
            request(vec![edit(id, value)]).validate().unwrap_err().code,
            Code::InvalidEdit
        );
        let mut timeline = Timeline::with_tracks(1);
        timeline.tracks[0].id = id;
        let before = timeline.clone();
        assert!(set(&mut timeline, id, value).is_err());
        assert_eq!(
            timeline, before,
            "invalid wide input refuses before conversion or write"
        );
    }
    let mut timeline = Timeline::with_tracks(1);
    timeline.tracks[0].id = id;
    timeline.tracks[0].muted = true;
    timeline.tracks[0].ducking = Some(ct_model::audio::Ducking::default());
    let original = timeline.clone();
    for value in [-60_000, -59_999, -6_000, 0, 12_000] {
        set(&mut timeline, id, value).unwrap();
        let expected = if value == -60_000 {
            0.0
        } else {
            ct_model::audio::db_to_gain((value as f32) / 1000.0)
        };
        assert_eq!(timeline.tracks[0].volume.to_bits(), expected.to_bits());
        let mut unchanged = original.clone();
        unchanged.tracks[0].volume = expected;
        assert_eq!(
            timeline, unchanged,
            "muted/ducking and every other saved field remain exact"
        );
    }
    timeline.tracks[0].muted = false;
    set(&mut timeline, id, -60_000).unwrap();
    assert_eq!(timeline.tracks[0].volume.to_bits(), 0.0f32.to_bits());
    assert!(
        !timeline.tracks[0].muted,
        "zero gain does not set saved mute"
    );
    set(&mut timeline, id, -59_999).unwrap();
    assert!(timeline.tracks[0].volume > 0.0);
    timeline.tracks[0].locked = true;
    let before = timeline.clone();
    assert_eq!(set(&mut timeline, id, -59_999), Err(EditError::Locked));
    assert_eq!(timeline, before);
    timeline.tracks[0].locked = false;
    timeline.tracks.push(timeline.tracks[0].clone());
    let before = timeline.clone();
    assert!(set(&mut timeline, id, 0).is_err());
    assert_eq!(timeline, before, "duplicate identity must not choose a row");
    assert_eq!(set(&mut timeline, TrackId(0), 0), Err(EditError::NotFound));
    assert_eq!(timeline, before, "zero is not interpreted as row index");
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "set_track_gain")
    );
}

#[test]
fn track_gain_actor_rolls_back_then_preserves_one_undo_and_saved_track_fields() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let target = project.timeline.tracks[0].id;
    let locked = project.timeline.tracks[1].id;
    project.timeline.tracks[0].name = Some("Original track".into());
    project.timeline.tracks[0].height = Some(96);
    project.timeline.tracks[0].muted = false;
    project.timeline.tracks[0].ducking = Some(ct_model::audio::Ducking::default());
    project.timeline.tracks[1].locked = true;
    let selected = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(900),
        "Retained manual cue".into(),
    );
    let mut child = Timeline::with_tracks(1);
    child.tracks[0].id = TrackId(777);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([60, 40, 20, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    app.state.selection = vec![selected];
    app.state.playhead = Time::from_millis(700);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1500)));
    let original = app.root_project().clone();
    let h = history(&app);
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    assert!(
        !edits::apply(&mut app, &[edit(target, 0)], "Same track gain")
            .unwrap()
            .changed
    );
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), h);
    for (operations, code, at) in [
        (
            vec![
                edit(target, -6000),
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: Some("must roll back".into()),
                },
            ],
            Code::NotFound,
            1,
        ),
        (
            vec![
                Edit::RenameTrack {
                    track: U64(target.0),
                    name: TrackName::Name("tentative".into()),
                },
                edit(locked, 0),
            ],
            Code::Locked,
            1,
        ),
        (vec![edit(TrackId(777), -6000)], Code::NotFound, 0),
    ] {
        let error = edits::apply(&mut app, &operations, "Atomic gain refusal")
            .err()
            .unwrap();
        assert_eq!((error.code, error.operation), (code, Some(at)));
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), h);
    }
    let outcome = edits::apply(&mut app, &[edit(target, -6000)], "Track gain").unwrap();
    assert!(outcome.changed);
    assert_eq!(
        outcome.operations,
        vec![EditResult::SetTrackGain {
            track: U64(target.0)
        }]
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].volume = ct_model::audio::db_to_gain(-6.0);
    assert_eq!(app.root_project(), &expected, "only Track.volume changes");
    let h = history(&app);
    assert!(
        !edits::apply(&mut app, &[edit(target, -6000)], "Same converted gain")
            .unwrap()
            .changed
    );
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), h);
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("track-gain.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
}
