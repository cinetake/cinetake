//! Saved-pair admission, raw readback and the existing scoped atomic Actor.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, MediaId, Project};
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
        None,
    )
}
fn op(id: ClipId, fade_in: Time, fade_out: Time) -> Edit {
    Edit::SetClipFades {
        clip: U64(id.0),
        fade_in: I64(fade_in.ticks()),
        fade_out: I64(fade_out.ticks()),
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
fn saved_fades_strict_ticks_raw_read_unique_audio_noop_atomic_undo_and_focused_fixedpoint() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let wire = json!({"edit":"set_clip_fades","clip":"18446744073709551615","fade_in":"0","fade_out":"9223372036854775807"});
    let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    for key in ["clip", "fade_in", "fade_out"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
        for invalid in [
            json!(null),
            json!(0),
            json!(1.5),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("9223372036854775808"),
        ] {
            // This last value is a valid U64 ID, but never a signed tick value.
            if key == "clip" && invalid == json!("9223372036854775808") {
                continue;
            }
            let mut bad = wire.clone();
            bad[key] = invalid;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    let mut extra = wire;
    extra["path"] = json!("not-a-grant");
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|s| s == "set_clip_fades")
    );
    let result = EditResult::SetClipFades { clip: U64(9) };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch {
            operations: vec![op(ClipId(9), Time(-1), Time::ZERO)],
        },
    };
    assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);

    let mut child = Timeline::with_tracks(2);
    let local = child.insert_clip(0, audio()).unwrap();
    let partner = child.insert_clip(1, audio()).unwrap();
    child.link_clips(&[local, partner]).unwrap();
    // Raw metadata remains observable on a silent, locked partner as well.
    child.tracks[1].clips[0].source = ClipSource::Color([1, 2, 3, 255]);
    child.tracks[1].clips[0].audio.fade_in = Time(i64::MIN);
    child.tracks[1].clips[0].audio.fade_out = Time(i64::MAX);
    child.tracks[1].locked = true;
    child.tracks[0].clips[0]
        .audio
        .volume
        .set_at(Time::from_millis(555), 0.5, true);
    child.tracks[0].clips[0].audio.pitch = 2.0;
    child.tracks[0].clips[0].audio.keep_pitch = false;
    let original_child = child.clone();
    for reason in 0..7 {
        let mut bad = original_child.clone();
        match reason {
            0 => bad.tracks[0].locked = true,
            1 => bad.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 255]),
            2 => bad.tracks[0].clips[0].duration = Time::ZERO,
            3 => bad.tracks[0].clips[0].duration = Time(-1),
            4 => {
                let duplicate = bad.tracks[0].clips[0].clone();
                bad.tracks[1].clips.push(duplicate);
            }
            _ => {}
        }
        let before = bad.clone();
        let pair = match reason {
            5 => (Time(-1), Time::ZERO),
            6 => (Time::from_millis(2000) + Time(1), Time::ZERO),
            _ => (Time::ZERO, Time::ZERO),
        };
        assert!(
            set(&mut bad, local, pair.0, pair.1).is_err(),
            "reason{reason}"
        );
        assert_eq!(bad, before);
    }
    let mut missing = original_child.clone();
    assert_eq!(
        set(&mut missing, ClipId(u64::MAX), Time::ZERO, Time::ZERO),
        Err(EditError::NotFound)
    );
    assert_eq!(missing, original_child);
    let mut legacy = original_child.clone();
    legacy.tracks[0].clips[0].audio.fade_in = Time(i64::MIN);
    legacy.tracks[0].clips[0].audio.fade_out = Time(i64::MAX);
    set(&mut legacy, local, Time::ZERO, Time::ZERO).unwrap();
    assert_eq!(
        legacy, original_child,
        "valid replacement repairs only the two legacy fades"
    );

    let mut project = Project::default();
    let mut wrapper = audio();
    wrapper.start = Time::from_millis(1000);
    wrapper.source_len = Some(wrapper.duration);
    wrapper.source = ClipSource::Group(Box::new(Group::new(child)));
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![local]);
    // Ordinary UI frames/history synchronize explicit edit-linked selection.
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
    let mut session = Session::new(&app, "owned-saved-fade-fixture".into()).unwrap();
    let page = dispatch(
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
    let Outcome::Inspection(page) = page.result.unwrap() else {
        panic!("raw read")
    };
    assert_eq!(
        page.clips[0].audio_fades,
        Some(ClipAudioFades {
            fade_in: I64(0),
            fade_out: I64(0)
        })
    );
    assert!(page.clips[1].locked);
    assert_eq!(
        page.clips[1].audio_fades,
        Some(ClipAudioFades {
            fade_in: I64(i64::MIN),
            fade_out: I64(i64::MAX)
        })
    );
    let mut old_row = serde_json::to_value(&page.clips[0]).unwrap();
    old_row.as_object_mut().unwrap().remove("audio_fades");
    assert!(
        serde_json::from_value::<ClipInfo>(old_row.clone())
            .unwrap()
            .audio_fades
            .is_none()
    );
    for invalid in [
        json!({"fade_in":"0"}),
        json!({"fade_in":"0","fade_out":0}),
        json!({"fade_in":"0","fade_out":"0","extra":true}),
    ] {
        old_row["audio_fades"] = invalid;
        assert!(serde_json::from_value::<ClipInfo>(old_row.clone()).is_err());
    }
    let raw: ClipAudioFades = serde_json::from_value(
        json!({"fade_in":"-9223372036854775808","fade_out":"9223372036854775807"}),
    )
    .unwrap();
    assert_eq!((raw.fade_in, raw.fade_out), (I64(i64::MIN), I64(i64::MAX)));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), old_history);
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            2,
            Command::EditBatch {
                operations: vec![op(local, Time::ZERO, Time::ZERO)]
            }
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), old_history);
    let fade = Time::from_millis(1500);
    let changed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        Command::EditBatch {
            operations: vec![op(local, fade, fade)],
        },
    );
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.unwrap()
    else {
        panic!("one saved pair")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipFades { clip: U64(local.0) }]
    );
    let mut expected = original.clone();
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(local).unwrap();
    timeline.tracks[at.track].clips[at.index].audio.fade_in = fade;
    timeline.tracks[at.track].clips[at.index].audio.fade_out = fade;
    assert_eq!(
        app.root_project(),
        &expected,
        "keys, partner, clocks, effects and all other saved fields remain exact"
    );
    let changed_history = history(&app);
    let failed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        4,
        Command::EditBatch {
            operations: vec![
                op(local, Time::ZERO, Time::ZERO),
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: None,
                },
            ],
        },
    )
    .result
    .unwrap_err();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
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
                operations: vec![op(local, fade, fade)]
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
        "even equality cannot normalize stale Root wrappers"
    );
    assert_eq!(history(&app), stale_history);
}
