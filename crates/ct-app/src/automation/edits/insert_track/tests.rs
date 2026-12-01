//! Strict relative IDs and ordinary allocation/transaction semantics only.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Clip, ClipSource, Group, Project, Time, Track};
use egui::Context;
use serde_json::json;

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 20, 30, 255]),
        Time::ZERO,
        None,
    )
}
fn edit(anchor: TrackId, side: TrackSide) -> Edit {
    Edit::InsertTrack {
        anchor: U64(anchor.0),
        side,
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
fn insert_track_strict_side_strings_unique_anchor_and_normal_allocator_are_exact() {
    for (side, tag) in [(TrackSide::Above, "above"), (TrackSide::Below, "below")] {
        let wire = json!({"edit":"insert_track","anchor":"9007199254740993","side":tag});
        let operation: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(operation, edit(TrackId(9_007_199_254_740_993), side));
        assert_eq!(serde_json::to_value(operation.clone()).unwrap(), wire);
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation]
                }
            }
            .validate()
            .is_ok()
        );
    }
    for side in [
        json!(null),
        json!(0),
        json!(true),
        json!("Above"),
        json!("left"),
        json!(" above"),
        json!({"above":null}),
        json!({"below":{}}),
    ] {
        assert!(
            serde_json::from_value::<Edit>(json!({"edit":"insert_track","anchor":"1","side":side}))
                .is_err()
        );
    }
    for bad in [
        json!({"edit":"insert_track","side":"above"}),
        json!({"edit":"insert_track","anchor":"1"}),
        json!({"edit":"insert_track","anchor":1,"side":"below"}),
        json!({"edit":"insert_track","anchor":"01","side":"below"}),
        json!({"edit":"insert_track","anchor":"-1","side":"below"}),
        json!({"edit":"insert_track","anchor":"18446744073709551616","side":"below"}),
        json!({"edit":"insert_track","anchor":"1","side":"below","index":0}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let result = EditResult::InsertTrack {
        track: U64(u64::MAX),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(result.clone()).unwrap())
            .unwrap(),
        result
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "insert_track")
    );
    let mut timeline = Timeline::with_tracks(2);
    timeline.insert_clip(0, picture()).unwrap();
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    timeline
        .captions
        .add(Time::ZERO, Time::from_millis(500), "Retained cue".into());
    timeline.tracks[1].locked = true;
    timeline.tracks[1].name = Some("Locked literal anchor".into());
    let anchor = timeline.tracks[1].id;
    let pending = timeline.new_clip_id();
    let original = timeline.clone();
    for (side, at) in [(TrackSide::Above, 2), (TrackSide::Below, 1)] {
        let mut actual = original.clone();
        let mut ordinary = original.clone();
        let expected_id = ordinary.add_track(at);
        let created = insert(&mut actual, anchor, side).unwrap();
        assert_eq!(created, expected_id);
        assert_ne!(created.0, pending.0);
        assert_eq!(actual, ordinary);
        assert_eq!(actual.tracks[at], Track::new(created));
        let retained: Vec<_> = actual
            .tracks
            .iter()
            .filter(|track| track.id != created)
            .cloned()
            .collect();
        assert_eq!(retained, original.tracks);
        assert_eq!(actual.captions, original.captions);
        assert_eq!(actual.markers, original.markers);
        assert_eq!(actual.camera, original.camera);
    }
    let mut missing = original.clone();
    assert_eq!(
        insert(&mut missing, TrackId(0), TrackSide::Above),
        Err(EditError::NotFound)
    );
    assert_eq!(missing, original);
    let mut duplicate = original.clone();
    duplicate.tracks[0].id = anchor;
    let before = duplicate.clone();
    assert_eq!(
        insert(&mut duplicate, anchor, TrackSide::Below),
        Err(EditError::InvalidTime)
    );
    assert_eq!(duplicate, before);
    let mut saved = serde_json::to_value(&original).unwrap();
    saved["next_id"] = json!(u64::MAX);
    saved["tracks"][0]["id"] = json!(u64::MAX);
    let mut loaded: Timeline = serde_json::from_value(saved).unwrap();
    let mut ordinary = loaded.clone();
    let expected = ordinary.add_track(1);
    assert_eq!(
        insert(&mut loaded, anchor, TrackSide::Below).unwrap(),
        expected
    );
    assert_eq!(loaded, ordinary);
}

#[test]
fn insert_track_actor_is_atomic_one_undo_local_and_refuses_ancestor_or_stale_refresh() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    let anchor = project.timeline.tracks[0].id;
    let selected = project.timeline.insert_clip(0, picture()).unwrap();
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    app.state.selection = vec![selected];
    app.state.playhead = Time::from_millis(700);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1000)));
    let original = app.root_project().clone();
    let h = history(&app);
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let error = edits::apply(
        &mut app,
        &[
            edit(anchor, TrackSide::Above),
            edit(TrackId(0), TrackSide::Below),
        ],
        "Refused insertion batch",
    )
    .err()
    .unwrap();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), h);
    let applied = edits::apply(
        &mut app,
        &[
            edit(anchor, TrackSide::Above),
            edit(anchor, TrackSide::Below),
        ],
        "Insert beside saved anchor",
    )
    .unwrap();
    assert!(applied.changed);
    let mut expected = original.clone();
    let above = expected.timeline.add_track(1);
    let below = expected.timeline.add_track(0);
    assert_eq!(
        applied.operations,
        vec![
            EditResult::InsertTrack {
                track: U64(above.0)
            },
            EditResult::InsertTrack {
                track: U64(below.0)
            }
        ]
    );
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let mut child = Timeline::with_tracks(2);
    let local = child.tracks[0].id;
    child.insert_clip(0, picture()).unwrap();
    child.tracks[0].locked = true;
    let mut root = Project::default();
    assert_eq!(local, root.timeline.tracks[0].id);
    let mut wrapper = picture();
    wrapper.source = ClipSource::Group(Box::new(Group::new(child)));
    wrapper.source_len = Some(wrapper.duration);
    let group = root.timeline.insert_clip(0, wrapper).unwrap();
    app.doc = Document::new(root, None);
    crate::ui::groups::navigate(&mut app, vec![group]);
    let original = app.root_project().clone();
    let applied = edits::apply(
        &mut app,
        &[edit(local, TrackSide::Below)],
        "Insert beside focused locked anchor",
    )
    .unwrap();
    let EditResult::InsertTrack { track } = &applied.operations[0] else {
        panic!()
    };
    let mut expected = original.clone();
    let ClipSource::Group(child) = &mut expected.timeline.tracks[0].clips[0].source else {
        panic!()
    };
    assert_eq!(child.timeline.add_track(0).0, track.0);
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        app.root_project().timeline.tracks.len(),
        2,
        "no root row is retargeted"
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[edit(local, TrackSide::Above)],
            "Locked ancestor"
        )
        .err()
        .unwrap()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].locked = false;
        let mut stale = picture();
        stale.duration = Time::from_millis(1000);
        stale.source_len = Some(stale.duration);
        let mut child = Timeline::with_tracks(1);
        child.insert_clip(0, picture()).unwrap();
        stale.source = ClipSource::Group(Box::new(Group::new(child)));
        p.timeline.insert_clip(1, stale).unwrap();
    });
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[edit(local, TrackSide::Above)],
            "Stale wrappers refuse"
        )
        .err()
        .unwrap()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
}
