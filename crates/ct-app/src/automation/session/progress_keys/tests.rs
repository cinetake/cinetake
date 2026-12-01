use super::*;
use crate::{EditorApp, settings::Settings};
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Keyframe, Time, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
    motion::MotionPath,
};
use serde_json::json;

#[test]
fn progress_pages_preserve_legacy_targets_raw_indices_and_values_with_strong_owner_revocation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut id = None;
    let mut absent = None;
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline = Timeline::with_tracks(2);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        let mut row = Behavior::new(BehaviorKind::Shake, BehaviorPhase::Exit, clip.duration);
        row.progress = Animatable::constant(-0.5);
        clip.transform.behaviors = vec![row; 34];
        let channel = Animatable {
            value: -0.0,
            keyframes: vec![
                Keyframe {
                    time: Time(i64::MAX),
                    value: f32::from_bits(0x7fc00029),
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(i64::MIN),
                    value: -0.0,
                    easing: Easing::EaseIn,
                },
                Keyframe {
                    time: Time(i64::MIN),
                    value: -7000.0,
                    easing: Easing::EaseOut,
                },
            ],
        };
        clip.transform.behaviors[33].progress = channel.clone();
        clip.transform.motion_path = Some(MotionPath {
            points: Vec::new(),
            progress: Animatable {
                value: f32::INFINITY,
                ..channel
            },
        });
        id = Some(project.timeline.insert_clip(0, clip).unwrap());
        absent = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Color([4; 4]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.duration = Time(-7);
        clip.source = ClipSource::Media {
            media: ct_model::MediaId(99),
            video_stream: None,
            audio_stream: Some(0),
        };
        project.timeline.tracks[0].locked = true;
    });
    let id = U64(id.unwrap().0);
    let mut session = Session::new(&app, "owned-progress-page-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let legacy = serde_json::to_vec(&(
        super::super::clip_behaviors::inspect(&app.project().timeline.tracks[0].clips[0]),
        super::super::clip_motion_path::inspect(&app.project().timeline.tracks[0].clips[0]),
    ))
    .unwrap();
    for target in [
        ClipProgressTarget::Behavior { index: U64(33) },
        ClipProgressTarget::MotionPath {},
    ] {
        let Outcome::ClipProgressKeysInfo { inspection: first } = session
            .inspect_clip_progress_keys(&app, id, target, 0, 1)
            .unwrap()
        else {
            panic!("raw progress page")
        };
        assert_eq!(first.document, session.document_ref(&app));
        assert_eq!(first.clip, id);
        assert_eq!(first.target, target);
        assert_eq!(first.total_count, U64(3));
        assert_eq!(first.next_offset, Some(U64(1)));
        assert_eq!(
            serde_json::to_value(&first.base_value).unwrap(),
            if matches!(target, ClipProgressTarget::Behavior { .. }) {
                json!("-0")
            } else {
                json!(null)
            }
        );
        assert_eq!(
            serde_json::to_value(&first.keys).unwrap(),
            json!([{"index":"0","time":"9223372036854775807","value":null,"easing":"hold"}])
        );
        let Outcome::ClipProgressKeysInfo { inspection: tail } = session
            .inspect_clip_progress_keys(&app, id, target, 1, 64)
            .unwrap()
        else {
            unreachable!()
        };
        assert_eq!(tail.next_offset, None);
        assert_eq!(
            serde_json::to_value(&tail.keys).unwrap(),
            json!([
                {"index":"1","time":"-9223372036854775808","value":"-0","easing":"ease_in"},
                {"index":"2","time":"-9223372036854775808","value":"-7000","easing":"ease_out"}
            ])
        );
        for offset in [3, u64::MAX] {
            assert!(
                matches!(session.inspect_clip_progress_keys(&app,id,target,offset,64).unwrap(),Outcome::ClipProgressKeysInfo { inspection } if inspection.total_count == U64(3) && inspection.keys.is_empty() && inspection.next_offset.is_none())
            );
        }
        for limit in [0, 65] {
            assert_eq!(
                session
                    .inspect_clip_progress_keys(&app, id, target, 0, limit)
                    .unwrap_err()
                    .code,
                Code::InvalidRequest
            );
        }
    }
    assert!(
        matches!(session.inspect_clip_progress_keys(&app,id,ClipProgressTarget::Behavior { index:U64(0) },0,64).unwrap(),Outcome::ClipProgressKeysInfo { inspection } if inspection.total_count == U64(0) && inspection.keys.is_empty() && inspection.base_value.as_ref().unwrap().as_str() == "-0.5" && inspection.next_offset.is_none())
    );
    for target in [
        ClipProgressTarget::Behavior { index: U64(34) },
        ClipProgressTarget::Behavior {
            index: U64(u64::MAX),
        },
    ] {
        assert_eq!(
            session
                .inspect_clip_progress_keys(&app, id, target, 0, 1)
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    assert_eq!(
        session
            .inspect_clip_progress_keys(
                &app,
                U64(absent.unwrap().0),
                ClipProgressTarget::MotionPath {},
                0,
                1
            )
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(
        session
            .inspect_clip_progress_keys(&app, U64(0), ClipProgressTarget::MotionPath {}, 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(
        session
            .inspect_clip_progress_keys(
                &app,
                U64(u64::MAX),
                ClipProgressTarget::MotionPath {},
                0,
                1
            )
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        app.project().timeline.tracks[0].clips[0]
            .transform
            .behaviors[33]
            .progress
            .keyframes[0]
            .value
            .to_bits(),
        0x7fc00029
    );
    assert_eq!(
        serde_json::to_vec(&(
            super::super::clip_behaviors::inspect(&app.project().timeline.tracks[0].clips[0]),
            super::super::clip_motion_path::inspect(&app.project().timeline.tracks[0].clips[0]),
        ))
        .unwrap(),
        legacy
    );
    app.doc.editor.apply_root_untracked(|project| {
        let copy = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(copy);
    });
    assert_eq!(
        session
            .inspect_clip_progress_keys(&app, id, ClipProgressTarget::MotionPath {}, 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    let request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: Some(session.document_ref(&app)),
        command: Command::InspectClipProgressKeys {
            clip: id,
            target: ClipProgressTarget::MotionPath {},
            offset: U64(0),
            limit: 1,
        },
    };
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, request)
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    app.doc.editor = previous;
    assert!(!session.observe(&app));
    let request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: Some(session.document_ref(&app)),
        command: Command::InspectClipProgressKeys {
            clip: id,
            target: ClipProgressTarget::MotionPath {},
            offset: U64(0),
            limit: 1,
        },
    };
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, request)
            .result
            .unwrap_err()
            .code,
        Code::Revoked,
        "restoring an old editor cannot restore the revoked read authority"
    );
}
