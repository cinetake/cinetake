//! Strict saved bool, exact field ownership and the ordinary focused Actor.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, MediaId, Project, Speed, Time};
use egui::Context;
use serde_json::json;

fn audio() -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: None,
            audio_stream: Some(3),
        },
        Time::ZERO,
        Some(Time::from_millis(4000)),
    );
    clip.speed = Speed::from_ppm(2_000_000);
    clip
}
fn op(id: ClipId, enabled: bool) -> Edit {
    Edit::SetClipKeepPitch {
        clip: U64(id.0),
        enabled,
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
fn keep_pitch_strict_raw_bool_unique_audio_speed_noop_exact_fields_undo_and_focused_guard() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for enabled in [false, true] {
        let wire =
            json!({"edit":"set_clip_keep_pitch","clip":"18446744073709551615","enabled":enabled});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
        for key in ["clip", "enabled"] {
            let mut bad = wire.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for invalid in [json!(null), json!("false"), json!(0), json!(1.0)] {
            let mut bad = wire.clone();
            bad["enabled"] = invalid;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for invalid in [
            json!(0),
            json!(null),
            json!("01"),
            json!("-1"),
            json!("18446744073709551616"),
        ] {
            let mut bad = wire.clone();
            bad["clip"] = invalid;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut bad = wire;
        bad["pitch"] = json!(0);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "set_clip_keep_pitch")
    );
    let result = EditResult::SetClipKeepPitch { clip: U64(9) };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let mut child = Timeline::with_tracks(2);
    let local = child.insert_clip(0, audio()).unwrap();
    let partner = child.insert_clip(1, audio()).unwrap();
    child.link_clips(&[local, partner]).unwrap();
    // A linked silent clip exposes its raw saved flag, but is not a setter target.
    child.tracks[1].clips[0].source = ClipSource::Color([1, 2, 3, 255]);
    child.tracks[1].clips[0].speed = Speed::NORMAL;
    child.tracks[1].clips[0].source_len = None;
    let clip = &mut child.tracks[0].clips[0];
    clip.audio.volume.set_at(Time::from_millis(555), 0.5, true);
    clip.audio.fade_in = Time::from_millis(200);
    clip.audio.fade_out = Time::from_millis(300);
    clip.audio.pitch = 3.5;
    let original_child = child.clone();
    for reason in 0..4 {
        let mut bad = original_child.clone();
        match reason {
            0 => bad.tracks[0].locked = true,
            1 => bad.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 255]),
            2 => bad.tracks[0].clips[0].speed = Speed::NORMAL,
            _ => {
                let duplicate = bad.tracks[0].clips[0].clone();
                bad.tracks[1].clips.push(duplicate);
            }
        }
        let before = bad.clone();
        assert!(
            set(&mut bad, local, true).is_err(),
            "reason{reason}: equality must not bypass admission"
        );
        assert_eq!(bad, before);
    }
    let mut missing = original_child.clone();
    assert_eq!(
        set(&mut missing, ClipId(u64::MAX), false),
        Err(EditError::NotFound)
    );
    assert_eq!(missing, original_child);
    let mut project = Project::default();
    let mut wrapper = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(2000),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    wrapper.audio.keep_pitch = false;
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![local]);
    crate::ui::clip_links::sync_selection(&mut app);
    app.state.playhead = Time::from_millis(333) + Time(7);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let old_history = history(&app);
    let mut session = Session::new(&app, "owned-keep-pitch-fixture".into()).unwrap();
    let Outcome::Inspection(page) = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    )
    .result
    .unwrap() else {
        panic!("raw read")
    };
    assert_eq!(page.clips[0].keep_pitch, Some(true));
    assert_eq!(
        page.clips[1].keep_pitch,
        Some(true),
        "silent source is still raw metadata"
    );
    let mut old = serde_json::to_value(&page.clips[0]).unwrap();
    old.as_object_mut().unwrap().remove("keep_pitch");
    let previous: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(previous.keep_pitch, None);
    assert_eq!(serde_json::to_value(previous).unwrap(), old);
    old["keep_pitch"] = json!(false);
    assert_eq!(
        serde_json::from_value::<ClipInfo>(old.clone())
            .unwrap()
            .keep_pitch,
        Some(false)
    );
    old["keep_pitch"] = json!("false");
    assert!(serde_json::from_value::<ClipInfo>(old).is_err());
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), old_history);
    let noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        2,
        Command::EditBatch {
            operations: vec![op(local, true)],
        },
    );
    assert!(
        matches!(&noop.result, Ok(Outcome::Edited { changed: false, .. })),
        "{noop:?}"
    );
    assert_eq!(history(&app), old_history);
    let changed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        Command::EditBatch {
            operations: vec![op(local, false)],
        },
    );
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.unwrap()
    else {
        panic!("one saved flag")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipKeepPitch { clip: U64(local.0) }]
    );
    let mut expected = original.clone();
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(local).unwrap();
    timeline.tracks[at.track].clips[at.index].audio.keep_pitch = false;
    assert_eq!(
        app.root_project(),
        &expected,
        "only one local bool changes, not partner/envelope/fades/pitch/speed/source clocks"
    );
    let changed_history = history(&app);
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        4,
        Command::EditBatch {
            operations: vec![
                op(local, true),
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
    assert_eq!(app.doc.editor.undo_id(), old_history.1);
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
                operations: vec![op(local, false)]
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
        "equality cannot normalize stale Root wrappers"
    );
    assert_eq!(history(&app), stale_history);
}
