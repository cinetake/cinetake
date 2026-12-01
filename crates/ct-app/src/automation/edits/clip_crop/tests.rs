//! Strict four-edge admission and current-scope transaction safety, no source I/O.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    Clip, Group, MediaId, Project, Time,
    annotation::{Annotation, ShapeKind},
};
use egui::Context;
use serde_json::json;

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 30, 50, 255]),
        Time::ZERO,
        None,
    )
}
fn op(id: ClipId, edges: [u64; 4]) -> Edit {
    Edit::SetClipCrop {
        clip: U64(id.0),
        left_ppm: U64(edges[0]),
        top_ppm: U64(edges[1]),
        right_ppm: U64(edges[2]),
        bottom_ppm: U64(edges[3]),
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
fn dispatch(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
    command: Command,
) -> Reply {
    let request = Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command,
    };
    session.dispatch(app, ctx, request)
}

#[test]
fn static_crop_strict_wire_checked_ppm_and_unique_picture_channel_preserve_all_other_fields() {
    let wire = json!({"edit":"set_clip_crop","clip":"18446744073709551615","left_ppm":"950000","top_ppm":"40000","right_ppm":"40000","bottom_ppm":"950000"});
    let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    for key in ["clip", "left_ppm", "top_ppm", "right_ppm", "bottom_ppm"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
        for invalid in [
            json!(null),
            json!(true),
            json!(0),
            json!(1.5),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut invalid_wire = wire.clone();
            invalid_wire[key] = invalid;
            assert!(serde_json::from_value::<Edit>(invalid_wire).is_err());
        }
    }
    let mut extra = wire;
    extra["time"] = json!("0");
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "set_clip_crop")
    );
    let result = EditResult::SetClipCrop {
        clip: U64(u64::MAX),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, picture()).unwrap();
    let partner = timeline.insert_clip(1, picture()).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    let clip = &mut timeline.tracks[0].clips[0];
    clip.name = Some("Retained crop source".into());
    clip.source_in = Time(7);
    clip.transform
        .position
        .set_at(Time::from_millis(77), [3.0, 4.0], true);
    clip.transform
        .scale
        .set_at(Time::from_millis(99), 1.25, true);
    clip.transform
        .rotation
        .set_at(Time::from_millis(111), 7.0, true);
    clip.transform
        .opacity
        .set_at(Time::from_millis(123), 0.75, true);
    clip.audio.volume.set_at(Time::from_millis(155), 0.5, true);
    timeline.tracks[1].clips[0].source_in = Time(7);
    timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(700),
        "Retained manual caption".into(),
    );
    let original = timeline.clone();
    for (edges, value) in [
        ([0, 0, 0, 0], [0.0; 4]),
        ([500000, 125000, 250000, 375000], [0.5, 0.125, 0.25, 0.375]),
        ([950000, 40000, 40000, 950000], [0.95, 0.04, 0.04, 0.95]),
    ] {
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![op(id, edges)],
            },
        };
        assert!(request.validate().is_ok());
        let mut actual = original.clone();
        set(&mut actual, id, edges).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.crop.value = value;
        assert_eq!(
            actual, expected,
            "only the requested static crop base changes, not any partner/curve/source clock"
        );
        assert_eq!(
            actual.tracks[0].clips[0]
                .transform
                .crop
                .value
                .map(f32::to_bits),
            value.map(f32::to_bits)
        );
        set(&mut actual, id, edges).unwrap();
        assert_eq!(actual, expected);
    }
    let mut zeros = original.clone();
    zeros.tracks[0].clips[0].transform.crop.value = [-0.0, 0.0, -0.0, 0.0];
    set(&mut zeros, id, [0; 4]).unwrap();
    assert_eq!(
        zeros.tracks[0].clips[0]
            .transform
            .crop
            .value
            .map(f32::to_bits),
        [(-0.0_f32).to_bits(), 0, (-0.0_f32).to_bits(), 0]
    );
    let mut repair = original.clone();
    repair.tracks[0].clips[0].transform.crop.value = [f32::NAN, -0.5, 2.0, f32::INFINITY];
    set(&mut repair, id, [500000, 0, 0, 0]).unwrap();
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.crop.value = [0.5, 0.0, 0.0, 0.0];
    assert_eq!(
        repair, expected,
        "explicit valid static replacement may repair only that legacy crop"
    );
    for edges in [
        [950001, 0, 0, 0],
        [0, 950001, 0, 0],
        [950000, 0, 40001, 0],
        [0, 40001, 0, 950000],
        [u64::MAX, 0, u64::MAX, 0],
        [0, u64::MAX, 0, u64::MAX],
    ] {
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![op(id, edges)],
            },
        };
        assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);
        let mut actual = original.clone();
        assert!(set(&mut actual, id, edges).is_err());
        assert_eq!(
            actual, original,
            "invalid integers refuse before additions/casts/publication"
        );
    }
    for reason in 0..5 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => actual.tracks[0].clips[0]
                .transform
                .crop
                .set_at(Time::ZERO, [0.0; 4], true),
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(3),
                }
            }
            3 => {
                actual.tracks[0].clips[0].source = ClipSource::Annotation(Box::new(
                    Annotation::shape(ShapeKind::Rectangle, [255; 4]),
                ))
            }
            _ => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
        }
        let before = actual.clone();
        assert!(
            set(&mut actual, id, [0; 4]).is_err(),
            "reason{reason}: equality never bypasses admission"
        );
        assert_eq!(actual, before);
    }
    let mut actual = original.clone();
    assert_eq!(
        set(&mut actual, ClipId(u64::MAX), [0; 4]),
        Err(EditError::NotFound)
    );
    assert_eq!(actual, original);
}

#[test]
fn crop_actor_noop_atomic_undo_and_nonroot_fixedpoint_refuse_stale_wrappers_even_for_equality() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut child = Timeline::with_tracks(2);
    let mut clip = picture();
    clip.transform.crop.value = [-0.0; 4];
    let local = child.insert_clip(0, clip).unwrap();
    let mut wrapper = picture();
    wrapper.start = Time::from_millis(1000);
    wrapper.source_len = Some(wrapper.duration);
    wrapper.source = ClipSource::Group(Box::new(Group::new(child)));
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![local]);
    app.state.playhead = Time::from_millis(333) + Time(7);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let original_history = history(&app);
    let mut session = Session::new(&app, "owned-static-crop-fixture".into()).unwrap();
    let noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        Command::EditBatch {
            operations: vec![op(local, [0; 4])],
        },
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), original_history);
    assert_eq!(
        app.project()
            .timeline
            .clip(local)
            .unwrap()
            .transform
            .crop
            .value
            .map(f32::to_bits),
        [(-0.0_f32).to_bits(); 4]
    );
    let changed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        2,
        Command::EditBatch {
            operations: vec![op(local, [500000, 0, 0, 0])],
        },
    );
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.unwrap()
    else {
        panic!("one static current-focus crop edit")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipCrop { clip: U64(local.0) }]
    );
    let mut expected = original.clone();
    let tl = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = tl.find(local).unwrap();
    tl.tracks[at.track].clips[at.index].transform.crop.value = [0.5, 0.0, 0.0, 0.0];
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    assert_ne!(changed_history.1, original_history.1);
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        Command::EditBatch {
            operations: vec![
                op(local, [250000, 0, 0, 0]),
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: None,
                },
            ],
        },
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    assert!(matches!(
        dispatch(&mut session, &mut app, &ctx, 4, Command::Undo {}).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), original_history.1);
    assert!(matches!(
        dispatch(&mut session, &mut app, &ctx, 5, Command::Redo {}).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        let wrapper = &mut project.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            6,
            Command::EditBatch {
                operations: vec![op(local, [500000, 0, 0, 0])]
            }
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(
        app.root_project(),
        &stale,
        "the new nonroot guard refuses an otherwise-equal crop before wrapper normalization"
    );
    assert_eq!(history(&app), stale_history);
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        project.timeline.tracks[at.track].locked = true;
    });
    let locked = app.root_project().clone();
    let locked_history = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            7,
            Command::EditBatch {
                operations: vec![op(local, [500000, 0, 0, 0])]
            }
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), locked_history);
}
