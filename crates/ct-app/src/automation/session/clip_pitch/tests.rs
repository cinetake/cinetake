//! One joined stored-scalar/read/write/scope witness; no DSP or source decoding.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{ClipSource, Group, MediaId, Project, Time, Timeline, audio::NoiseRemoval};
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
fn op(id: ct_model::ClipId, value: i64) -> Edit {
    Edit::SetClipPitch {
        clip: U64(id.0),
        millisemitones: I64(value),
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
fn pitch_scalar_wire_raw_read_envelopes_noop_repair_and_atomic_focused_history_remain_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.audio_pitch, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for value in ["-0", "-20", "20", "0.125"] {
        let wire = json!({"state":"finite","semitones":value});
        let summary: ClipAudioPitch = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(summary).unwrap(), wire);
    }
    for bad in [
        json!({"state":"finite"}),
        json!({"state":"finite","semitones":0}),
        json!({"state":"finite","semitones":"1.0"}),
        json!({"state":"finite","semitones":"NaN"}),
        json!({"state":"finite","semitones":"0","custom":true}),
        json!({"state":"custom"}),
        json!({"state":"invalid","semitones":"0"}),
    ] {
        assert!(serde_json::from_value::<ClipAudioPitch>(bad).is_err());
    }
    let mut raw = audio();
    raw.audio.pitch = 20.0;
    raw.audio.volume.set_at(Time::ZERO, 1.0, true);
    let ClipAudioPitch::Finite { semitones } = inspect(&raw) else {
        panic!("volume keys are not a pitch custom state")
    };
    assert_eq!(semitones.as_str(), "20");
    raw.source = ClipSource::Color([1, 2, 3, 255]);
    assert_eq!(
        inspect(&raw),
        ClipAudioPitch::Finite { semitones },
        "raw scalar read never adds source eligibility"
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        raw.audio.pitch = value;
        let bits = raw.audio.pitch.to_bits();
        assert_eq!(inspect(&raw), ClipAudioPitch::Invalid {});
        assert_eq!(raw.audio.pitch.to_bits(), bits);
    }
    assert_eq!(
        serde_json::to_value(ClipAudioPitch::Invalid {}).unwrap(),
        json!({"state":"invalid"})
    );
    for value in [-12000, 0, 12000] {
        let wire = json!({"edit":"set_clip_pitch","clip":"18446744073709551615","millisemitones":value.to_string()});
        let operation: Edit = serde_json::from_value(wire.clone()).unwrap();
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
    for bad in [
        json!({"edit":"set_clip_pitch","clip":"1"}),
        json!({"edit":"set_clip_pitch","millisemitones":"0"}),
        json!({"edit":"set_clip_pitch","clip":"01","millisemitones":"0"}),
        json!({"edit":"set_clip_pitch","clip":"1","millisemitones":0}),
        json!({"edit":"set_clip_pitch","clip":"1","millisemitones":"-0"}),
        json!({"edit":"set_clip_pitch","clip":"1","millisemitones":"+1"}),
        json!({"edit":"set_clip_pitch","clip":"1","millisemitones":"0","time":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "set_clip_pitch")
    );
    let result = EditResult::SetClipPitch {
        clip: U64(u64::MAX),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    assert_eq!(
        MAX_CLIP_PITCH_MILLISEMITONES as f32 / 1000.0,
        ct_model::timeline::MAX_PITCH
    );
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut child = Timeline::with_tracks(2);
    let mut clip = audio();
    clip.audio.pitch = -0.0;
    clip.audio.keep_pitch = false;
    clip.audio.fade_in = Time::from_millis(100);
    clip.audio.fade_out = Time::from_millis(200);
    clip.audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.25 });
    clip.audio.volume.set_at(Time::ZERO, 1.0, true);
    clip.audio
        .volume
        .set_at(Time::from_millis(1000), 0.75, true);
    let local = child.insert_clip(0, clip).unwrap();
    let partner = child.insert_clip(1, audio()).unwrap();
    child.link_clips(&[local, partner]).unwrap();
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
    app.set_selection(vec![local, partner]);
    app.state.playhead = Time::from_millis(333) + Time(7);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let original_history = history(&app);
    let envelope = app
        .project()
        .timeline
        .clip(local)
        .unwrap()
        .audio
        .volume
        .clone();
    let mut session = Session::new(&app, "owned-static-clip-pitch-fixture".into()).unwrap();
    let read = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = read.result.unwrap() else {
        panic!("current stored pitch row")
    };
    assert!(
        matches!(page.clips.iter().find(|row|row.id==U64(local.0)).unwrap().audio_pitch.as_ref(),Some(ClipAudioPitch::Finite{semitones}) if semitones.as_str()=="-0")
    );
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), original_history);
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            2,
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
            .pitch
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let changed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        Command::EditBatch {
            operations: vec![op(local, 12000)],
        },
    );
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.unwrap()
    else {
        panic!("volume envelopes must not block scalar pitch")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipPitch { clip: U64(local.0) }]
    );
    let mut expected = original.clone();
    let tl = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = tl.find(local).unwrap();
    tl.tracks[at.track].clips[at.index].audio.pitch = 12.0;
    assert_eq!(
        app.root_project(),
        &expected,
        "only pitch changes, not fades/effects/keep_pitch/speed/envelope/source/partners"
    );
    let changed_history = history(&app);
    assert_ne!(changed_history.1, original_history.1);
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        4,
        Command::EditBatch {
            operations: vec![
                op(local, -12000),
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
        dispatch(&mut session, &mut app, &ctx, 5, Command::Undo {}).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), original_history.1);
    assert!(matches!(
        dispatch(&mut session, &mut app, &ctx, 6, Command::Redo {}).result,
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
    for value in [-12001, 12001, i64::MIN, i64::MAX] {
        let operation = op(local, value);
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation.clone()]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        let before = app.root_project().clone();
        let h = history(&app);
        assert_eq!(
            edits::apply(&mut app, &[operation], "Bad pitch domain")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(app.root_project(), &before);
        assert_eq!(history(&app), h);
    }
    app.doc.editor.apply_untracked(|project| {
        let at = project.timeline.find(local).unwrap();
        project.timeline.tracks[at.track].locked = true;
    });
    let locked = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            7,
            Command::EditBatch {
                operations: vec![op(local, 12000)]
            }
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_untracked(|project| {
        let at = project.timeline.find(local).unwrap();
        project.timeline.tracks[at.track].locked = false;
        project.timeline.tracks[at.track].clips[at.index]
            .audio
            .pitch = -20.0;
    });
    let mut repaired = app.root_project().clone();
    let tl = repaired.timeline.at_path_mut(&[group]).unwrap();
    let at = tl.find(local).unwrap();
    tl.tracks[at.track].clips[at.index].audio.pitch = 0.5;
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            8,
            Command::EditBatch {
                operations: vec![op(local, 500)]
            }
        )
        .result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &repaired);
    assert_eq!(
        app.project().timeline.clip(local).unwrap().audio.volume,
        envelope
    );
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        let wrapper = &mut project.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let stale = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            9,
            Command::EditBatch {
                operations: vec![op(local, 500)]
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
        "equal pitch cannot normalize a stale Root wrapper"
    );
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        project.timeline.tracks[at.track].locked = true;
    });
    let locked = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            10,
            Command::EditBatch {
                operations: vec![op(local, 500)]
            }
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), h);
}
