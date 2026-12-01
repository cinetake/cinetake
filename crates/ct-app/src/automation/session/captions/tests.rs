//! Pure generated projects: accepted local caption data and strict read authority.
use super::*;
use ct_model::captions::{CaptionFade, CaptionTypewriter};
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Time, Timeline};
use serde_json::json;

fn fixture() -> (Context, EditorApp, ClipId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    for index in 0..70 {
        let (start, end) = if index == 0 {
            (
                Time::from_millis(100) + Time(7),
                Time::from_millis(500) + Time(11),
            )
        } else {
            (
                Time::from_millis(index * 1000),
                Time::from_millis(index * 1000 + 500),
            )
        };
        let text = match index {
            0 => format!("{}界", "x".repeat(1023)),
            1 => "🙂".repeat(256),
            2 => "<script>\"literal\"\ntext".into(),
            _ => format!("Accepted cue {index}"),
        };
        let id = project.timeline.captions.add(start, end, text);
        if index == 0 {
            let cue = project.timeline.captions.cue_mut(id).unwrap();
            cue.fade = Some(CaptionFade::preset(end - start));
            cue.typewriter = Some(CaptionTypewriter::preset(end - start));
        }
    }
    let mut child = Timeline::with_tracks(1);
    child.captions.add(
        Time::from_millis(50),
        Time::from_millis(150),
        "Focused local only".into(),
    );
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
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(5000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.state.playhead = Time::from_millis(123);
    app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(200)));
    app.state.selection = vec![group];
    (ctx, app, group)
}
fn request(sequence: u64, document: Option<DocumentRef>, command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document,
        command,
    }
}
fn reference(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
) -> DocumentRef {
    match session
        .dispatch(
            app,
            ctx,
            request(
                sequence,
                None,
                Command::Inspect {
                    clip_offset: U64(0),
                    marker_offset: U64(0),
                    limit: 1,
                },
            ),
        )
        .result
        .unwrap()
    {
        Outcome::Inspection(info) => info.document,
        other => panic!("existing inspect must issue document reference: {other:?}"),
    }
}
fn page(reply: Reply) -> CaptionInspection {
    match reply.result.unwrap() {
        Outcome::CaptionInspection(info) => info,
        other => panic!("expected caption page: {other:?}"),
    }
}
#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selection: Vec<ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
    transcription_busy: bool,
}
fn snapshot(app: &EditorApp) -> Snapshot {
    Snapshot {
        project: app.root_project().clone(),
        revision: app.doc.editor.revision(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        selection: app.state.selection.clone(),
        playhead: app.state.playhead,
        range: app.state.timeline.range,
        transcription_busy: app.transcription_review.is_busy(),
    }
}

#[test]
fn caption_inspect_wire_requires_canonical_offset_bounded_page_and_no_extra_fields() {
    let valid = json!({"command":"inspect_captions","offset":"18446744073709551615","limit":64});
    let command: Command = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(&command).unwrap(), valid);
    assert!(request(1, None, command).validate().is_ok());
    for value in [
        json!({"command":"inspect_captions","offset":0,"limit":1}),
        json!({"command":"inspect_captions","offset":"01","limit":1}),
        json!({"command":"inspect_captions","offset":"18446744073709551616","limit":1}),
        json!({"command":"inspect_captions","offset":"0","limit":1,"path":"unapproved"}),
    ] {
        assert!(serde_json::from_value::<Command>(value).is_err());
    }
    for limit in [0, 65] {
        assert_eq!(
            request(
                1,
                None,
                Command::InspectCaptions {
                    offset: U64(0),
                    limit
                }
            )
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
    }
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|command| command == "inspect_captions")
    );
}

#[test]
fn caption_pages_are_utf8_bounded_borrowed_local_ticks_and_read_only() {
    let (ctx, mut app, group) = fixture();
    let mut empty_app =
        EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut empty_session = Session::new(&empty_app, "empty-caption-test-token".into()).unwrap();
    let empty_before = snapshot(&empty_app);
    let empty_doc = reference(&mut empty_session, &mut empty_app, &ctx, 1);
    let empty = page(empty_session.dispatch(
        &mut empty_app,
        &ctx,
        request(
            2,
            Some(empty_doc),
            Command::InspectCaptions {
                offset: U64(0),
                limit: 64,
            },
        ),
    ));
    assert_eq!(empty.count, U64(0));
    assert!(empty.captions.is_empty());
    assert_eq!(empty.next_offset, None);
    assert_eq!(snapshot(&empty_app), empty_before);
    let mut session = Session::new(&app, "caption-inspect-test-token".into()).unwrap();
    let before = snapshot(&app);
    let doc = reference(&mut session, &mut app, &ctx, 1);
    let first = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            2,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(0),
                limit: 1,
            },
        ),
    ));
    assert_eq!(first.document, doc);
    assert_eq!(first.count, U64(70));
    assert!(!first.scope_locked);
    assert_eq!(first.next_offset, Some(U64(1)));
    let cue = &first.captions[0];
    assert_eq!(cue.id.0, before.project.timeline.captions.cues[0].id.0);
    assert_eq!(cue.start, I64((Time::from_millis(100) + Time(7)).ticks()));
    assert_eq!(cue.end, I64((Time::from_millis(500) + Time(11)).ticks()));
    assert_eq!(cue.text, "x".repeat(1023));
    assert!(cue.text_truncated && cue.has_fade && cue.has_typewriter);
    let wire = serde_json::to_value(cue).unwrap();
    assert!(wire["id"].is_string() && wire["start"].is_string() && wire["end"].is_string());
    let middle = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            3,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(1),
                limit: 64,
            },
        ),
    ));
    assert_eq!(middle.captions.len(), 64);
    assert_eq!(middle.captions[0].text, "🙂".repeat(256));
    assert!(!middle.captions[0].text_truncated);
    assert_eq!(middle.captions[1].text, "<script>\"literal\"\ntext");
    assert_eq!(middle.next_offset, Some(U64(65)));
    let tail = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            4,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(65),
                limit: 64,
            },
        ),
    ));
    assert_eq!(tail.captions.len(), 5);
    assert_eq!(tail.next_offset, None);
    let empty = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            5,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(u64::MAX),
                limit: 64,
            },
        ),
    ));
    assert!(empty.captions.is_empty());
    assert_eq!(empty.next_offset, None);
    assert_eq!(snapshot(&app), before);
    assert!(app.doc.editor.focus(vec![group]));
    let focused_before = snapshot(&app);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(
                    6,
                    Some(doc),
                    Command::InspectCaptions {
                        offset: U64(0),
                        limit: 64
                    }
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let doc = reference(&mut session, &mut app, &ctx, 7);
    let focused = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            8,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(0),
                limit: 64,
            },
        ),
    ));
    assert_eq!(focused.count, U64(1));
    assert_eq!(focused.document.focus, vec![U64(group.0)]);
    assert_eq!(focused.captions[0].text, "Focused local only");
    assert_eq!(
        focused.captions[0].start,
        I64(Time::from_millis(50).ticks())
    );
    assert_eq!(snapshot(&app), focused_before);
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let locked_before = snapshot(&app);
    assert!(app.is_focused_scope_locked());
    let doc = reference(&mut session, &mut app, &ctx, 9);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(
                    10,
                    Some(doc),
                    Command::InspectCaptions {
                        offset: U64(0),
                        limit: 1
                    }
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(snapshot(&app), locked_before);
}

#[test]
fn caption_refs_busy_typing_retry_and_owner_replacement_never_edit_or_finish() {
    let (ctx, mut app, _) = fixture();
    let mut session = Session::new(&app, "caption-ref-test-token".into()).unwrap();
    let before = snapshot(&app);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(
                    1,
                    None,
                    Command::InspectCaptions {
                        offset: U64(0),
                        limit: 1
                    }
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let doc = reference(&mut session, &mut app, &ctx, 2);
    let mut wrong = doc.clone();
    wrong.token.push('x');
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(
                    3,
                    Some(wrong),
                    Command::InspectCaptions {
                        offset: U64(0),
                        limit: 1
                    }
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let req = request(
        4,
        Some(doc.clone()),
        Command::InspectCaptions {
            offset: U64(0),
            limit: 1,
        },
    );
    let original = session.dispatch(&mut app, &ctx, req.clone());
    assert!(original.result.is_ok());
    assert_eq!(snapshot(&app), before);
    app.edit_project_live("Unfinished UI text", |project| {
        project.timeline.tracks[0].name = Some("Typing".into());
        Ok(())
    });
    assert!(app.has_open_live_edit());
    let typing = snapshot(&app);
    assert_eq!(
        session.dispatch(&mut app, &ctx, req.clone()),
        original,
        "exact retry is the old receipt, not a fresh read"
    );
    let mut conflict = req.clone();
    conflict.command = Command::InspectCaptions {
        offset: U64(1),
        limit: 1,
    };
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, conflict)
            .result
            .unwrap_err()
            .code,
        Code::RetryConflict
    );
    let current = reference(&mut session, &mut app, &ctx, 5);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(
                    6,
                    Some(current),
                    Command::InspectCaptions {
                        offset: U64(0),
                        limit: 1
                    }
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    assert_eq!(snapshot(&app), typing);
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert!(session.is_revoked());
    assert!(app.has_open_live_edit());
    assert_eq!(snapshot(&app), typing);
}

#[path = "tests/effects.rs"]
mod effects;

#[path = "tests/colors.rs"]
mod colors;

#[path = "tests/alignment.rs"]
mod alignment;

#[path = "tests/typography.rs"]
mod typography_observation;

#[path = "tests/font.rs"]
mod font_observation;
