use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*, session::Session},
    document::Document,
};
use ct_model::{
    Clip, ClipSource, Group, Project, Time, Timeline,
    annotation::DEFAULT_FONT,
    captions::{CaptionFade, CaptionFormat, CaptionTypewriter},
};
use egui::Context;
use serde_json::json;

fn op(caption: CaptionId, font: &str) -> Edit {
    Edit::SetCaptionFont {
        caption: U64(caption.0),
        font: font.into(),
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
fn request(session: &Session, app: &EditorApp, sequence: u64, operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::EditBatch { operations },
    }
}

#[test]
fn caption_font_literal_utf8_controls_empty_noop_atomic_undo_and_focused_guards_preserve_other_fields()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let wire =
        json!({"edit":"set_caption_font","caption":"9007199254740993","font":"  界 e\u{301}  "});
    let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    for key in ["caption", "font"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for value in [json!(null), json!(12), json!(true)] {
        let mut bad = wire.clone();
        bad["font"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut bad = wire;
    bad["size"] = json!(32);
    assert!(serde_json::from_value::<Edit>(bad).is_err());
    assert_eq!(
        serde_json::to_value(EditResult::SetCaptionFont { caption: U64(1) }).unwrap(),
        json!({"edit":"set_caption_font","caption":"1"})
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "set_caption_font")
    );

    let mut lane = CaptionTrack::parse("WEBVTT\n\nNOTE retained import\nliteral\n\ncue\n00:00:00.100 --> 00:00:00.900 align:start\nLiteral words\n\nother\n00:00:01.000 --> 00:00:01.800\nOther words\n", CaptionFormat::WebVtt).unwrap();
    let id = lane.cues[0].id;
    let cue = &mut lane.cues[0];
    cue.style.text.size = 37.125;
    cue.style.margin = -0.0;
    cue.style.text.bold = true;
    cue.style.text.italic = true;
    cue.style.text.color = [21, 34, 55, 89];
    cue.style.background = Some([17, 19, 23, 0]);
    cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
    cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    let original = lane.clone();
    for font in [
        String::new(),
        DEFAULT_FONT.into(),
        "  界 e\u{301}  ".into(),
        "C:\\literal-family-not-a-file.ttf".into(),
        "x".repeat(256),
        "é".repeat(128),
    ] {
        assert!(valid_caption_font(&font));
        let valid = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![op(id, &font)],
            },
        };
        assert!(valid.validate().is_ok());
        set(&mut lane, id, &font).unwrap();
        let mut expected = original.clone();
        expected.cues[0].style.text.font = font.clone();
        assert_eq!(
            lane, expected,
            "only literal font changes; all styles/import/curves/other cues remain"
        );
        assert_eq!(lane.cues[0].style.margin.to_bits(), (-0.0f32).to_bits());
        set(&mut lane, id, &font).unwrap();
        assert_eq!(lane, expected);
    }
    for font in [
        "x".repeat(257),
        "é".repeat(129),
        "x\0y".into(),
        "x\ny".into(),
        "x\ty".into(),
        "x\u{7f}y".into(),
        "x\u{85}y".into(),
    ] {
        let before = lane.clone();
        assert!(!valid_caption_font(&font));
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![op(id, &font)]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        assert!(set(&mut lane, id, &font).is_err());
        assert_eq!(lane, before);
    }
    assert_eq!(
        set(&mut lane, CaptionId(u64::MAX), ""),
        Err(EditError::NotFound)
    );
    lane.cues.push(lane.cues[0].clone());
    let duplicate = lane.clone();
    let equal = lane.cues[0].style.text.font.clone();
    assert!(set(&mut lane, id, &equal).is_err());
    assert_eq!(lane, duplicate);

    let mut child = Timeline::with_tracks(1);
    child.captions = original;
    child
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
    let original = app.root_project().clone();
    let initial = history(&app);
    let mut session = Session::new(&app, "caption-font-test".into()).unwrap();
    let noop = request(&session, &app, 1, vec![op(id, DEFAULT_FONT)]);
    assert!(matches!(
        session.dispatch(&mut app, &ctx, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), initial);
    let changed_request = request(&session, &app, 2, vec![op(id, "")]);
    let changed = session.dispatch(&mut app, &ctx, changed_request.clone());
    assert!(
        matches!(&changed.result, Ok(Outcome::Edited { changed: true, operations, .. }) if operations == &vec![EditResult::SetCaptionFont { caption: U64(id.0) }])
    );
    let mut expected = original.clone();
    expected
        .timeline
        .at_path_mut(&[group])
        .unwrap()
        .captions
        .cue_mut(id)
        .unwrap()
        .style
        .text
        .font
        .clear();
    assert_eq!(
        app.root_project(),
        &expected,
        "empty is different stored data from DEFAULT_FONT"
    );
    let after = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), changed);
    assert_eq!(history(&app), after);
    let rollback = request(
        &session,
        &app,
        3,
        vec![op(id, "Rolled back family"), op(CaptionId(u64::MAX), "")],
    );
    let failure = session
        .dispatch(&mut app, &ctx, rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), after);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), initial.1);
    let undone = history(&app);
    let noop = request(&session, &app, 4, vec![op(id, DEFAULT_FONT)]);
    assert!(matches!(
        session.dispatch(&mut app, &ctx, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), undone, "literal equality preserves Redo");
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    app.reopen_live_edit(app.doc.editor.undo_id(), "Retained human gesture");
    let before = history(&app);
    let noop = request(&session, &app, 5, vec![op(id, "")]);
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
    let noop = request(&session, &app, 6, vec![op(id, "")]);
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
        edits::apply(&mut app, &[op(id, "")], "Stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
}
