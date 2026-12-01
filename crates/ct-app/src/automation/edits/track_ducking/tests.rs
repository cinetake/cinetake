//! Exact saved controls and ordinary actor safety, without DSP/source work.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, Project, Time};
use egui::Context;
use serde_json::json;

fn op(id: TrackId, depth: u64, threshold: i64, attack: u64, release: u64) -> Edit {
    Edit::SetTrackDucking {
        track: U64(id.0),
        depth_millidb: U64(depth),
        threshold_millidb: I64(threshold),
        attack_ms: U64(attack),
        release_ms: U64(release),
    }
}
fn clear_op(id: TrackId) -> Edit {
    Edit::ClearTrackDucking { track: U64(id.0) }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
fn request(session: &Session, app: &EditorApp, sequence: u64, command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command,
    }
}
fn dispatch(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
    command: Command,
) -> Reply {
    let request = request(session, app, sequence, command);
    session.dispatch(app, ctx, request)
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}

#[test]
fn track_ducking_domains_unique_focus_locks_noop_atomic_history_and_fixedpoint_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for (depth, threshold, attack, release) in [(0, -70_000, 5, 50), (40_000, -10_000, 1000, 5000)]
    {
        let wire = json!({"edit":"set_track_ducking","track":"9007199254740993","depth_millidb":depth.to_string(),"threshold_millidb":threshold.to_string(),"attack_ms":attack.to_string(),"release_ms":release.to_string()});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
        for key in [
            "track",
            "depth_millidb",
            "threshold_millidb",
            "attack_ms",
            "release_ms",
        ] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
    }
    for wire in [
        json!({"edit":"set_track_ducking","track":"1","depth_millidb":"+1","threshold_millidb":"-40000","attack_ms":"5","release_ms":"50"}),
        json!({"edit":"set_track_ducking","track":"1","depth_millidb":"0","threshold_millidb":"-0","attack_ms":"5","release_ms":"50"}),
        json!({"edit":"set_track_ducking","track":"1","depth_millidb":"0","threshold_millidb":"-40000","attack_ms":"05","release_ms":"50"}),
        json!({"edit":"set_track_ducking","track":"1","depth_millidb":"0","threshold_millidb":"-40000","attack_ms":"5","release_ms":50}),
        json!({"edit":"clear_track_ducking","track":"01"}),
        json!({"edit":"clear_track_ducking","track":"1","depth_millidb":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(wire).is_err());
    }
    for name in ["set_track_ducking", "clear_track_ducking"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|entry| entry == name)
        );
    }
    for result in [
        EditResult::SetTrackDucking { track: U64(7) },
        EditResult::ClearTrackDucking { track: U64(7) },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
    let mut local = Timeline::with_tracks(2);
    let target = local.tracks[0].id;
    local.tracks[0].name = Some("Keep name".into());
    local.tracks[0].volume = 0.75;
    local.tracks[0].muted = true;
    let baseline = local.clone();
    for (depth, threshold, attack, release) in [(0, -70_000, 5, 50), (40_000, -10_000, 1000, 5000)]
    {
        set(&mut local, target, depth, threshold, attack, release).unwrap();
        let mut expected = baseline.clone();
        expected.tracks[0].ducking = Some(Ducking {
            depth_db: depth as f32 / 1000.0,
            threshold_db: threshold as f32 / 1000.0,
            attack_ms: attack as f32,
            release_ms: release as f32,
        });
        assert_eq!(
            local, expected,
            "only the complete saved ducking config changes"
        );
    }
    clear(&mut local, target).unwrap();
    clear(&mut local, target).unwrap();
    assert_eq!(local, baseline);
    for (depth, threshold, attack, release) in [
        (40_001, -40_000, 5, 50),
        (u64::MAX, -40_000, 5, 50),
        (0, -70_001, 5, 50),
        (0, -9_999, 5, 50),
        (0, i64::MIN, 5, 50),
        (0, i64::MAX, 5, 50),
        (0, -40_000, 4, 50),
        (0, -40_000, 1001, 50),
        (0, -40_000, 5, 49),
        (0, -40_000, 5, 5001),
    ] {
        let before = local.clone();
        assert_eq!(
            set(&mut local, target, depth, threshold, attack, release),
            Err(EditError::InvalidTime)
        );
        assert_eq!(local, before);
        let req = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: batch(vec![op(target, depth, threshold, attack, release)]),
        };
        assert_eq!(req.validate().unwrap_err().code, Code::InvalidEdit);
    }
    let invalid = Ducking {
        depth_db: f32::INFINITY,
        threshold_db: -1.0,
        attack_ms: -5.0,
        release_ms: 0.0,
    };
    local.tracks[0].ducking = Some(invalid);
    set(&mut local, target, 20_000, -40_000, 5, 50).unwrap();
    assert_eq!(local.tracks[0].ducking.unwrap().depth_db, 20.0);
    local.tracks[0].ducking = Some(invalid);
    clear(&mut local, target).unwrap();
    assert_eq!(
        local, baseline,
        "explicit valid set/clear can replace invalid target metadata"
    );
    local.tracks[0].locked = true;
    let before = local.clone();
    assert_eq!(clear(&mut local, target), Err(EditError::Locked));
    assert_eq!(
        set(&mut local, target, 0, -40_000, 5, 50),
        Err(EditError::Locked)
    );
    assert_eq!(local, before);
    local.tracks[0].locked = false;
    local.tracks.push(local.tracks[0].clone());
    let before = local.clone();
    assert!(clear(&mut local, target).is_err());
    assert!(set(&mut local, target, 0, -40_000, 5, 50).is_err());
    assert_eq!(
        clear(&mut local, TrackId(u64::MAX)),
        Err(EditError::NotFound)
    );
    assert_eq!(local, before);

    let mut child = Timeline::with_tracks(2);
    let child_track = child.tracks[0].id;
    let negative_zero = Ducking {
        depth_db: -0.0,
        threshold_db: -40.0,
        attack_ms: 5.0,
        release_ms: 50.0,
    };
    child.tracks[0].ducking = Some(negative_zero);
    child.tracks[0].volume = 0.75;
    child.tracks[1].locked = true;
    let selected = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child.captions.add(
        Time::ZERO,
        Time::from_millis(500),
        "Preserve manual cue".into(),
    );
    let mut project = Project::default();
    project.timeline.tracks[0].ducking = Some(Ducking::default());
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    assert_eq!(app.doc.editor.path(), &[group]);
    app.set_selection(vec![selected]);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let initial_history = history(&app);
    let mut session = Session::new(&app, "ducking-focused-controls-test".into()).unwrap();
    let noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        batch(vec![op(child_track, 0, -40_000, 5, 50)]),
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), initial_history);
    assert_eq!(
        app.project().timeline.tracks[0]
            .ducking
            .unwrap()
            .depth_db
            .to_bits(),
        (-0.0f32).to_bits()
    );
    let set_request = request(
        &session,
        &app,
        2,
        batch(vec![op(child_track, 20_000, -40_000, 5, 50)]),
    );
    let set_reply = session.dispatch(&mut app, &ctx, set_request.clone());
    assert!(matches!(
        &set_reply.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].ducking = Some(Ducking {
        depth_db: 20.0,
        ..negative_zero
    });
    assert_eq!(
        app.root_project(),
        &expected,
        "current local track only; root and locked sibling remain exact"
    );
    let changed_history = history(&app);
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        batch(vec![
            clear_op(child_track),
            Edit::RenameClip {
                clip: U64(u64::MAX),
                name: None,
            },
        ]),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    dispatch(&mut session, &mut app, &ctx, 4, Command::Undo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), initial_history.1);
    dispatch(&mut session, &mut app, &ctx, 5, Command::Redo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &expected);
    let retry_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, set_request), set_reply);
    assert_eq!(history(&app), retry_history);
    let clear_reply = dispatch(
        &mut session,
        &mut app,
        &ctx,
        6,
        batch(vec![clear_op(child_track)]),
    );
    assert!(matches!(
        clear_reply.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let cleared = app.root_project().clone();
    let cleared_history = history(&app);
    let clear_noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        7,
        batch(vec![clear_op(child_track)]),
    );
    assert!(matches!(
        clear_noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), cleared_history);
    dispatch(&mut session, &mut app, &ctx, 8, Command::Undo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &expected);
    dispatch(&mut session, &mut app, &ctx, 9, Command::Redo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &cleared);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );

    app.doc.editor.apply_root_untracked(|root| {
        let wrapper = &mut root.timeline.tracks[0].clips[0];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(Time::from_millis(3000));
    });
    let stale_before = app.root_project().clone();
    let stale_history = history(&app);
    for operation in [
        clear_op(child_track),
        op(child_track, 20_000, -40_000, 5, 50),
    ] {
        assert_eq!(
            edits::apply(&mut app, &[operation], "Refuse stale wrapper")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(app.root_project(), &stale_before);
        assert_eq!(history(&app), stale_history);
    }
    app.doc.editor.apply_root_untracked(|root| {
        let wrapper = &mut root.timeline.tracks[0].clips[0];
        wrapper.duration = Time::from_millis(2000);
        wrapper.source_len = Some(Time::from_millis(2000));
    });
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = true);
    let locked_before = app.root_project().clone();
    let locked_history = history(&app);
    for (sequence, operation) in [
        (10, clear_op(child_track)),
        (11, op(child_track, 20_000, -40_000, 5, 50)),
    ] {
        assert_eq!(
            dispatch(
                &mut session,
                &mut app,
                &ctx,
                sequence,
                batch(vec![operation])
            )
            .result
            .unwrap_err()
            .code,
            Code::Locked
        );
        assert_eq!(app.root_project(), &locked_before);
        assert_eq!(history(&app), locked_history);
    }
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = false);
    app.doc
        .editor
        .apply_root_untracked(|root| root.timeline.tracks[0].locked = true);
    let ancestor_before = app.root_project().clone();
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            12,
            batch(vec![clear_op(child_track)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &ancestor_before);
    app.doc
        .editor
        .apply_root_untracked(|root| root.timeline.tracks[0].locked = false);
    let idle_before = app.root_project().clone();
    let idle_history = history(&app);
    app.reopen_live_edit(
        app.doc.editor.undo_id(),
        "Keep the current human gesture unchanged",
    );
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            13,
            batch(vec![clear_op(child_track)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    assert_eq!(history(&app), idle_history);
    assert_eq!(app.root_project(), &idle_before);
    app.finish_live_edit();
    let mut stale = request(&session, &app, 14, batch(vec![clear_op(child_track)]));
    stale.document.as_mut().unwrap().epoch.0 += 1;
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(app.root_project(), &idle_before);
    assert_eq!(history(&app), idle_history);
}
