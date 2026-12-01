//! Static linear gain admission and ordinary atomic scope/history, without decoding.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    Clip, ClipSource, Group, MediaId, Project, Time,
    audio::{Compressor, Limiter, NoiseRemoval, Normalize},
};
use egui::Context;
use serde_json::json;

fn audio() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: None,
            audio_stream: Some(3),
        },
        Time::ZERO,
        Some(Time::from_millis(5000)),
    )
}
fn op(id: ClipId, ppm: u64) -> Edit {
    Edit::SetClipGain {
        clip: U64(id.0),
        gain_ppm: U64(ppm),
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
fn static_clip_gain_strict_wire_bounds_noop_and_legacy_repair_change_only_the_volume_base() {
    let wire = json!({"edit":"set_clip_gain","clip":"18446744073709551615","gain_ppm":"4000000"});
    let operation: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(operation).unwrap(), wire);
    for missing in [
        json!({"edit":"set_clip_gain","clip":"1"}),
        json!({"edit":"set_clip_gain","gain_ppm":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for key in ["clip", "gain_ppm"] {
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
            let mut bad = wire.clone();
            bad[key] = invalid;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    let mut extra = wire;
    extra["time"] = json!("0");
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "set_clip_gain")
    );
    let result = EditResult::SetClipGain {
        clip: U64(u64::MAX),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, audio()).unwrap();
    let partner = timeline.insert_clip(1, audio()).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    let clip = &mut timeline.tracks[0].clips[0];
    clip.name = Some("Retained audio properties".into());
    clip.audio.fade_in = Time::from_millis(100);
    clip.audio.fade_out = Time::from_millis(200);
    clip.audio.pitch = 3.0;
    clip.audio.keep_pitch = false;
    clip.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.25 });
    clip.audio.effects.normalize = Some(Normalize { peak_db: -2.0 });
    clip.audio.effects.compressor = Some(Compressor::default());
    clip.audio.effects.limiter = Some(Limiter::default());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [3.0, 4.0], true);
    clip.transform
        .crop
        .set_at(Time::from_millis(99), [0.1, 0.0, 0.0, 0.0], true);
    timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(700),
        "Retained manual cue".into(),
    );
    let original = timeline.clone();
    for (ppm, value) in [
        (0, 0.0),
        (125000, 0.125),
        (500000, 0.5),
        (1000000, 1.0),
        (4000000, 4.0),
    ] {
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![op(id, ppm)],
            },
        };
        assert!(request.validate().is_ok());
        let mut actual = original.clone();
        set(&mut actual, id, ppm).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].audio.volume.value = value;
        assert_eq!(
            actual, expected,
            "no fades/effects/pitch/source/time/partner/other-channel rewrite"
        );
        assert_eq!(
            actual.tracks[0].clips[0].audio.volume.value.to_bits(),
            value.to_bits()
        );
        set(&mut actual, id, ppm).unwrap();
        assert_eq!(actual, expected);
    }
    let mut zeros = original.clone();
    zeros.tracks[0].clips[0].audio.volume.value = -0.0;
    set(&mut zeros, id, 0).unwrap();
    assert_eq!(
        zeros.tracks[0].clips[0].audio.volume.value.to_bits(),
        (-0.0_f32).to_bits()
    );
    for legacy in [-1.0, 5.0, f32::NAN, f32::INFINITY] {
        let mut actual = original.clone();
        actual.tracks[0].clips[0].audio.volume.value = legacy;
        set(&mut actual, id, 500000).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].audio.volume.value = 0.5;
        assert_eq!(
            actual, expected,
            "only explicit static replacement repairs the old value"
        );
    }
    for ppm in [4_000_001, u64::MAX] {
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![op(id, ppm)],
            },
        };
        assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);
        let mut actual = original.clone();
        assert!(set(&mut actual, id, ppm).is_err());
        assert_eq!(actual, original);
    }
    for reason in 0..4 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => actual.tracks[0].clips[0]
                .audio
                .volume
                .set_at(Time::ZERO, 1.0, true),
            2 => actual.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 255]),
            _ => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
        }
        let before = actual.clone();
        assert!(
            set(&mut actual, id, 1000000).is_err(),
            "reason{reason}: equality never bypasses admission"
        );
        assert_eq!(actual, before);
    }
    let mut actual = original.clone();
    assert_eq!(
        set(&mut actual, ClipId(u64::MAX), 0),
        Err(EditError::NotFound)
    );
    assert_eq!(actual, original);
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, audio()).unwrap();
    let mut groups = Timeline::with_tracks(1);
    let group = groups
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let mut expected = groups.clone();
    expected.tracks[0].clips[0].audio.volume.value = 0.5;
    set(&mut groups, group, 500000).unwrap();
    assert_eq!(
        groups, expected,
        "has_audio includes ordinary audio-bearing Group wrappers"
    );
}

#[test]
fn gain_actor_noop_atomic_undo_and_nonroot_fixedpoint_keep_ownership_and_old_wrappers() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut child = Timeline::with_tracks(2);
    let mut clip = audio();
    clip.audio.volume.value = -0.0;
    let local = child.insert_clip(0, clip).unwrap();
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
    let mut session = Session::new(&app, "owned-static-clip-gain-fixture".into()).unwrap();
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            1,
            Command::EditBatch {
                operations: vec![op(local, 0)]
            }
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), original_history);
    assert_eq!(
        app.project()
            .timeline
            .clip(local)
            .unwrap()
            .audio
            .volume
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let changed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        2,
        Command::EditBatch {
            operations: vec![op(local, 500000)],
        },
    );
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.unwrap()
    else {
        panic!("one current-focus static gain edit")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipGain { clip: U64(local.0) }]
    );
    let mut expected = original.clone();
    let tl = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = tl.find(local).unwrap();
    tl.tracks[at.track].clips[at.index].audio.volume.value = 0.5;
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
                op(local, 1500000),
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
    let undo = app.doc.editor.undo_id();
    app.reopen_live_edit(undo, "Human gain typing remains owned");
    let live_history = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            6,
            Command::EditBatch {
                operations: vec![op(local, 500000)]
            }
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), live_history);
    app.finish_live_edit();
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
            7,
            Command::EditBatch {
                operations: vec![op(local, 500000)]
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
        "equal gain cannot normalize an old nonroot wrapper"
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
            8,
            Command::EditBatch {
                operations: vec![op(local, 500000)]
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
