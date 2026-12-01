use super::*;
use crate::{EditorApp, settings::Settings};
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Keyframe, Time, Timeline, motion::MotionPath,
};
use serde_json::json;

#[test]
fn motion_points_page_reads137_raw_pairs_on_legacy_audio_without_geometry_or_progress_validation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut id = None;
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline = Timeline::with_tracks(2);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        clip.transform.motion_path = Some(MotionPath {
            points: (0..137)
                .map(|index| match index {
                    0 => [0.0, -0.0],
                    1 => [f32::from_bits(0x7fc00029), -7.25],
                    2 => [f32::INFINITY, f32::NEG_INFINITY],
                    3 => [-0.0, 0.0],
                    _ => [index as f32 / 8.0, -(index as f32 / 4.0)],
                })
                .collect(),
            progress: Animatable {
                value: f32::from_bits(0x7fc00041),
                keyframes: vec![
                    Keyframe {
                        time: Time(i64::MAX),
                        value: f32::INFINITY,
                        easing: Easing::Hold,
                    },
                    Keyframe {
                        time: Time(i64::MIN),
                        value: -0.0,
                        easing: Easing::EaseIn,
                    },
                    Keyframe {
                        time: Time(i64::MIN),
                        value: f32::NAN,
                        easing: Easing::EaseOut,
                    },
                ],
            },
        });
        id = Some(project.timeline.insert_clip(0, clip).unwrap());
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Media {
            media: ct_model::MediaId(902),
            video_stream: None,
            audio_stream: Some(7),
        };
        clip.start = Time(-13);
        clip.duration = Time(-7);
        clip.source_in = Time(-99);
        project.timeline.tracks[0].locked = true;
    });
    let id = U64(id.unwrap().0);
    let session = Session::new(&app, "owned-motion-point-page-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    );
    let summary =
        super::super::clip_motion_path::inspect(&app.project().timeline.tracks[0].clips[0]);
    let ClipMotionPathInfo::Saved {
        point_count,
        points,
        points_truncated,
        ..
    } = &summary
    else {
        panic!("saved summary")
    };
    assert_eq!(*point_count, U64(137));
    assert_eq!(points.len(), 64);
    assert!(*points_truncated);
    let summary = serde_json::to_vec(&summary).unwrap();
    let mut all = Vec::new();
    for (offset, count, next) in [
        (0, 64, Some(U64(64))),
        (64, 64, Some(U64(128))),
        (128, 9, None),
    ] {
        let Outcome::ClipMotionPointsInfo { inspection } = session
            .inspect_clip_motion_points(&app, id, offset, 64)
            .unwrap()
        else {
            panic!("point page")
        };
        assert_eq!(inspection.document, session.document_ref(&app));
        assert_eq!(inspection.clip, id);
        assert_eq!(inspection.total_count, U64(137));
        assert_eq!(inspection.points.len(), count);
        assert_eq!(inspection.next_offset, next);
        all.extend(inspection.points);
    }
    assert_eq!(
        all.iter().map(|point| point.index).collect::<Vec<_>>(),
        (0..137).map(U64).collect::<Vec<_>>()
    );
    assert_eq!(
        serde_json::to_value(&all[..4]).unwrap(),
        json!([
            {"index":"0","point":["0","-0"]},{"index":"1","point":[null,"-7.25"]},
            {"index":"2","point":[null,null]},{"index":"3","point":["-0","0"]}
        ])
    );
    assert_eq!(
        serde_json::to_value(&all[136]).unwrap(),
        json!({"index":"136","point":["17","-34"]})
    );
    for offset in [137, u64::MAX] {
        assert!(
            matches!(session.inspect_clip_motion_points(&app,id,offset,64).unwrap(),Outcome::ClipMotionPointsInfo { inspection } if inspection.total_count == U64(137) && inspection.points.is_empty() && inspection.next_offset.is_none())
        );
    }
    for limit in [0, 65] {
        assert_eq!(
            session
                .inspect_clip_motion_points(&app, id, 0, limit)
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert_eq!(
        session
            .inspect_clip_motion_points(&app, U64(0), 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(
        session
            .inspect_clip_motion_points(&app, U64(u64::MAX), 0, 1)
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
            app.doc.is_dirty(),
            app.doc.editor.identity_epoch()
        ),
        history
    );
    assert_eq!(
        serde_json::to_vec(&super::super::clip_motion_path::inspect(
            &app.project().timeline.tracks[0].clips[0]
        ))
        .unwrap(),
        summary
    );
    let saved = app.project().timeline.tracks[0].clips[0]
        .transform
        .motion_path
        .as_ref()
        .unwrap();
    assert_eq!(saved.points[1][0].to_bits(), 0x7fc00029);
    assert_eq!(saved.progress.value.to_bits(), 0x7fc00041);
    assert_eq!(saved.progress.keyframes[0].time, Time(i64::MAX));
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].transform.motion_path = None
    });
    assert_eq!(
        session
            .inspect_clip_motion_points(&app, id, u64::MAX, 1)
            .unwrap_err()
            .code,
        Code::NotFound
    );
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].transform.motion_path = Some(MotionPath {
            points: Vec::new(),
            progress: Animatable::constant(f32::NAN),
        })
    });
    for offset in [0, u64::MAX] {
        assert!(
            matches!(session.inspect_clip_motion_points(&app,id,offset,64).unwrap(),Outcome::ClipMotionPointsInfo { inspection } if inspection.total_count == U64(0) && inspection.points.is_empty() && inspection.next_offset.is_none())
        );
    }
    app.doc.editor.apply_root_untracked(|project| {
        let copy = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(copy);
    });
    assert_eq!(
        session
            .inspect_clip_motion_points(&app, id, 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
