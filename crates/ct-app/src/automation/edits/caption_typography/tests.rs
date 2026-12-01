use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*, session::Session},
    document::Document,
};
use ct_model::{
    Clip, ClipSource, Group, Project, Time, Timeline,
    captions::{CaptionFade, CaptionFormat, CaptionTypewriter},
};
use egui::Context;
use serde_json::json;

fn lane() -> CaptionTrack {
    let mut lane = CaptionTrack::parse(
        "WEBVTT\n\nNOTE original import\nretained\n\nfirst\n00:00:00.100 --> 00:00:00.900 align:start\nLiteral words\n\nsecond\n00:00:01.000 --> 00:00:01.800\nOther words\n",
        CaptionFormat::WebVtt,
    )
    .unwrap();
    let cue = &mut lane.cues[0];
    cue.style.text.size = 8.0;
    cue.style.margin = -0.0;
    cue.style.text.font = "Generated font declaration".into();
    cue.style.text.bold = true;
    cue.style.text.italic = true;
    cue.style.text.padding = 19.0;
    cue.style.text.line_height = 1.1;
    cue.style.text.color = [21, 34, 55, 89];
    cue.style.background = Some([17, 19, 23, 0]);
    cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
    cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    lane
}
fn size(id: CaptionId, value: u64) -> Edit {
    Edit::SetCaptionSize {
        caption: U64(id.0),
        size_millipixels: U64(value),
    }
}
fn margin(id: CaptionId, value: u64) -> Edit {
    Edit::SetCaptionMargin {
        caption: U64(id.0),
        margin_millipixels: U64(value),
    }
}
fn request(session: &Session, app: &EditorApp, sequence: u64, operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::EditBatch { operations },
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
fn caption_typography_strict_wire_bounds_and_only_scalar_changes_preserve_bits_and_metadata() {
    let id = CaptionId(1);
    for (tag, field, low, high) in [
        ("set_caption_size", "size_millipixels", 8000, 300_000),
        ("set_caption_margin", "margin_millipixels", 0, 1_000_000),
    ] {
        let mut wire = json!({"edit":tag,"caption":"9007199254740993"});
        wire[field] = json!(low.to_string());
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
        for key in ["caption", field] {
            let mut invalid = wire.clone();
            invalid.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        for value in [
            json!(low),
            json!(8.5),
            json!("08"),
            json!("-1"),
            json!(null),
        ] {
            let mut invalid = wire.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        let mut invalid = wire;
        invalid["font"] = json!("not a font API");
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
        for value in [low as u64, high as u64] {
            let operation = if field == "size_millipixels" {
                size(id, value)
            } else {
                margin(id, value)
            };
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
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|entry| entry == tag)
        );
    }
    for operation in [
        size(id, 0),
        size(id, 7999),
        size(id, 300_001),
        size(id, u64::MAX),
        margin(id, 1_000_001),
        margin(id, u64::MAX),
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    assert_eq!(
        serde_json::to_value(EditResult::SetCaptionSize { caption: U64(1) }).unwrap(),
        json!({"edit":"set_caption_size","caption":"1"})
    );
    assert_eq!(
        serde_json::to_value(EditResult::SetCaptionMargin { caption: U64(1) }).unwrap(),
        json!({"edit":"set_caption_margin","caption":"1"})
    );

    let mut lane = lane();
    let id = lane.cues[0].id;
    let original = lane.clone();
    set_size(&mut lane, id, 8000).unwrap();
    set_margin(&mut lane, id, 0).unwrap();
    assert_eq!(lane, original);
    assert_eq!(lane.cues[0].style.margin.to_bits(), (-0.0f32).to_bits());
    for value in [8000, 37_125, 300_000] {
        set_size(&mut lane, id, value).unwrap();
        let mut expected = original.clone();
        expected.cues[0].style.text.size = value as f32 / 1000.0;
        assert_eq!(
            lane, expected,
            "only size changes, all import/curves/other cues remain"
        );
    }
    lane = original.clone();
    for value in [0, 24_125, 1_000_000] {
        set_margin(&mut lane, id, value).unwrap();
        let mut expected = original.clone();
        if value != 0 {
            expected.cues[0].style.margin = value as f32 / 1000.0;
        }
        assert_eq!(lane, expected, "only margin changes");
    }
    for (is_size, value) in [
        (true, 7999),
        (true, u64::MAX),
        (false, 1_000_001),
        (false, u64::MAX),
    ] {
        let before = lane.clone();
        assert!(
            if is_size {
                set_size(&mut lane, id, value)
            } else {
                set_margin(&mut lane, id, value)
            }
            .is_err()
        );
        assert_eq!(lane, before);
    }
    assert_eq!(
        set_size(&mut lane, CaptionId(u64::MAX), 8000),
        Err(EditError::NotFound)
    );
    lane.cues.push(lane.cues[0].clone());
    let duplicate = lane.clone();
    assert!(set_size(&mut lane, id, 8000).is_err());
    assert!(set_margin(&mut lane, id, 0).is_err());
    assert_eq!(lane, duplicate);
    lane = original.clone();
    lane.cues[0].style.text.size = f32::INFINITY;
    set_size(&mut lane, id, 8000).unwrap();
    assert_eq!(
        lane, original,
        "explicit size repairs only its invalid scalar"
    );
}

#[test]
fn caption_typography_focused_batch_noop_atomic_undo_locks_live_and_fixedpoint_are_ordinary() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut child = Timeline::with_tracks(1);
    child.captions = lane();
    let caption = child.captions.cues[0].id;
    let selected = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut project = Project::default();
    let group = project
        .timeline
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
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![selected]);
    app.state.timeline.captions.selected = Some(caption);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let ui = (
        app.state.selection.clone(),
        app.state.timeline.captions.selected,
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let initial = history(&app);
    let mut session = Session::new(&app, "caption-typography-test".into()).unwrap();
    let noop = request(
        &session,
        &app,
        1,
        vec![size(caption, 8000), margin(caption, 0)],
    );
    assert!(matches!(
        session.dispatch(&mut app, &ctx, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), initial);
    assert_eq!(
        app.project().timeline.captions.cues[0]
            .style
            .margin
            .to_bits(),
        (-0.0f32).to_bits()
    );
    let failure = request(
        &session,
        &app,
        2,
        vec![size(caption, 37_125), margin(CaptionId(u64::MAX), 24_125)],
    );
    let failure = session
        .dispatch(&mut app, &ctx, failure)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), initial);
    let changed_request = request(
        &session,
        &app,
        3,
        vec![size(caption, 37_125), margin(caption, 24_125)],
    );
    let reply = session.dispatch(&mut app, &ctx, changed_request.clone());
    assert!(
        matches!(&reply.result, Ok(Outcome::Edited { changed: true, operations, .. }) if operations == &vec![
        EditResult::SetCaptionSize { caption: U64(caption.0) }, EditResult::SetCaptionMargin { caption: U64(caption.0) }])
    );
    let mut expected = original.clone();
    let cue = expected
        .timeline
        .at_path_mut(&[group])
        .unwrap()
        .captions
        .cue_mut(caption)
        .unwrap();
    cue.style.text.size = 37.125;
    cue.style.margin = 24.125;
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), reply);
    assert_eq!(history(&app), changed_history);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), initial.1);
    let undone = history(&app);
    let noop = request(
        &session,
        &app,
        4,
        vec![size(caption, 8000), margin(caption, 0)],
    );
    assert!(matches!(
        session.dispatch(&mut app, &ctx, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), undone, "no-op retains Redo");
    assert_eq!(
        app.project().timeline.captions.cues[0]
            .style
            .margin
            .to_bits(),
        (-0.0f32).to_bits()
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.timeline.captions.selected,
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    app.reopen_live_edit(app.doc.editor.undo_id(), "Retained gesture");
    let before = history(&app);
    let noop = request(&session, &app, 5, vec![size(caption, 37_125)]);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, noop)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    assert_eq!(history(&app), before);
    app.finish_live_edit();
    app.doc
        .editor
        .apply_root_untracked(|root| root.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let noop = request(&session, &app, 6, vec![margin(caption, 24_125)]);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, noop)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    app.doc.editor.apply_root_untracked(|root| {
        root.timeline.tracks[0].locked = false;
        let wrapper = &mut root.timeline.tracks[0].clips[0];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(Time::from_millis(3000));
    });
    let stale = app.root_project().clone();
    assert_eq!(
        edits::apply(&mut app, &[size(caption, 37_125)], "Stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
}
