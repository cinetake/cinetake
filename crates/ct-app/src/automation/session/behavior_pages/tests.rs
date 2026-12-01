use super::*;
use crate::{EditorApp, settings::Settings};
use ct_model::{
    Clip, ClipSource, Easing, Keyframe, Time, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
};
use serde_json::json;

#[test]
fn behavior_pages_observe_raw_saved_rows_endpoints_nulls_and_empty_bounds_without_summary_changes()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut id = None;
    let mut empty = None;
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline = Timeline::with_tracks(2);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        for (index, kind) in BehaviorKind::ALL.into_iter().enumerate() {
            let mut behavior = Behavior::new(kind, BehaviorPhase::ALL[index % 3], clip.duration);
            behavior.amount = if index == 0 {
                -0.0
            } else if index == 1 {
                f32::NAN
            } else {
                -7000.0
            };
            behavior.cycles = if index == 1 { f32::INFINITY } else { -7.25 };
            behavior.progress.value = if index == 1 { f32::NEG_INFINITY } else { -0.0 };
            behavior.progress.keyframes = vec![
                Keyframe {
                    time: Time(i64::MAX),
                    value: f32::NAN,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(i64::MIN),
                    value: f32::INFINITY,
                    easing: Easing::EaseIn,
                },
            ];
            clip.transform.behaviors.push(behavior);
        }
        id = Some(project.timeline.insert_clip(0, clip).unwrap());
        empty = Some(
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
    let id = id.unwrap();
    let session = Session::new(&app, "owned-behavior-page-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let summary = serde_json::to_vec(&super::super::clip_behaviors::inspect(
        &app.project().timeline.tracks[0].clips[0],
    ))
    .unwrap();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let Outcome::ClipBehaviorsInfo { inspection: first } = session
        .inspect_clip_behaviors(&app, U64(id.0), 0, 2)
        .unwrap()
    else {
        panic!("behavior page expected")
    };
    assert_eq!(first.document, session.document_ref(&app));
    assert_eq!(first.clip, U64(id.0));
    assert_eq!(first.total_count, U64(6));
    assert_eq!(first.next_offset, Some(U64(2)));
    assert_eq!(
        serde_json::to_value(&first.rows).unwrap(),
        json!([
            {"index":"0","kind":"fade","phase":"entry","amount":"-0","cycles":"-7.25","progress":{"value":"-0","key_count":"2","first_key":"9223372036854775807","last_key":"-9223372036854775808"}},
            {"index":"1","kind":"pop","phase":"during","amount":null,"cycles":null,"progress":{"value":null,"key_count":"2","first_key":"9223372036854775807","last_key":"-9223372036854775808"}}
        ])
    );
    let Outcome::ClipBehaviorsInfo { inspection: tail } = session
        .inspect_clip_behaviors(&app, U64(id.0), 2, 64)
        .unwrap()
    else {
        unreachable!()
    };
    assert_eq!(
        tail.rows.iter().map(|row| row.index).collect::<Vec<_>>(),
        vec![U64(2), U64(3), U64(4), U64(5)]
    );
    assert_eq!(tail.rows[0].amount.as_ref().unwrap().as_str(), "-7000");
    assert_eq!(tail.next_offset, None);
    for offset in [6, u64::MAX] {
        assert!(
            matches!(session.inspect_clip_behaviors(&app,U64(id.0),offset,64).unwrap(),Outcome::ClipBehaviorsInfo { inspection } if inspection.total_count == U64(6) && inspection.rows.is_empty() && inspection.next_offset.is_none())
        );
    }
    assert!(
        matches!(session.inspect_clip_behaviors(&app,U64(empty.unwrap().0),0,1).unwrap(),Outcome::ClipBehaviorsInfo { inspection } if inspection.total_count == U64(0) && inspection.rows.is_empty() && inspection.next_offset.is_none())
    );
    for limit in [0, 65] {
        assert_eq!(
            session
                .inspect_clip_behaviors(&app, U64(id.0), 0, limit)
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert_eq!(
        session
            .inspect_clip_behaviors(&app, U64(0), 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(
        session
            .inspect_clip_behaviors(&app, U64(u64::MAX), 0, 1)
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(
        serde_json::to_vec(&super::super::clip_behaviors::inspect(
            &app.project().timeline.tracks[0].clips[0]
        ))
        .unwrap(),
        summary
    );
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    app.doc.editor.apply_root_untracked(|project| {
        let duplicate = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(duplicate);
    });
    assert_eq!(
        session
            .inspect_clip_behaviors(&app, U64(id.0), 0, 1)
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
