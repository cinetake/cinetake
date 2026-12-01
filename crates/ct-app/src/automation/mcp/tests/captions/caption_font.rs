//! Literal caption-family metadata through the real authenticated MCP service.
use super::*;
use crate::automation::protocol::{CaptionFontInfo, Edit, EditResult};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(fixture, replies))
}
fn edit(
    sequence: u64,
    document: &crate::automation::protocol::DocumentRef,
    operations: Vec<Edit>,
) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
}
fn set(id: ct_model::captions::CaptionId, font: &str) -> Edit {
    Edit::SetCaptionFont {
        caption: U64(id.0),
        font: font.into(),
    }
}

#[test]
fn actual_mcp_caption_font_read_literal_empty_default_retry_noop_rollback_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [320,180];
        project.timeline.captions = ct_model::captions::CaptionTrack::parse("WEBVTT\n\nname\n00:00:00.100 --> 00:00:01.000 align:start\nLiteral cue\n\nsecond\n00:00:01.100 --> 00:00:02.000\nOther cue\n", ct_model::captions::CaptionFormat::WebVtt).unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.style.text.italic = true;
        cue.style.text.font = "Original literal family".into();
        cue.style.text.size = 28.5;
        cue.fade = Some(CaptionFade::with_durations(cue.end-cue.start, Time::from_millis(50), Time::from_millis(75)).unwrap());
        cue.typewriter = Some(CaptionTypewriter::with_reveal_duration(cue.end-cue.start, Time::from_millis(300)).unwrap());
    });
    let original = fixture.app.root_project().clone();
    let id = original.timeline.captions.cues[0].id;
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    fixture.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |request| client.exchange(request),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("bootstrap expected");
    };
    let mut read = request(2);
    read.document = Some(initial.document.clone());
    read.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    let Outcome::CaptionInspection(page) = exchange(&mut fixture, &send, &replies, read)
        .result
        .unwrap()
    else {
        panic!("caption flags expected");
    };
    assert_eq!(
        page.captions[0].font,
        Some(CaptionFontInfo {
            name: "Original literal family".into(),
            name_truncated: false
        })
    );
    let change = edit(
        3,
        &initial.document,
        vec![set(id, "  Literal family / path-shaped text  ")],
    );
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one change expected");
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetCaptionFont { caption: U64(id.0) }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.captions.cues[0].style.text.font =
        "  Literal family / path-shaped text  ".into();
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(exchange(&mut fixture, &send, &replies, change), changed);
    let mut read = request(4);
    read.document = Some(document.clone());
    read.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    let Outcome::CaptionInspection(page) = exchange(&mut fixture, &send, &replies, read)
        .result
        .unwrap()
    else {
        panic!("fresh flags expected");
    };
    assert_eq!(
        page.captions[0].font,
        Some(CaptionFontInfo {
            name: "  Literal family / path-shaped text  ".into(),
            name_truncated: false
        })
    );
    let undo = fixture.app.doc.editor.undo_id();
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                5,
                &document,
                vec![set(id, "  Literal family / path-shaped text  ")]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(fixture.app.doc.editor.undo_id(), undo);
    let failure = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            6,
            &document,
            vec![
                set(id, "Rollback family"),
                Edit::RemoveCaption {
                    caption: U64(u64::MAX),
                },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!(failure.operation, Some(1));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo);
    let path = fixture.path("caption-font.ctproj");
    fixture.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(7);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &original);
    let mut redo = request(8);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &expected);
    // Empty and DEFAULT_FONT have the existing same SansSerif render policy,
    // but are intentionally distinct authored strings, never normalized aliases.
    let mut fresh = request(9);
    fresh.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(page) = exchange(&mut fixture, &send, &replies, fresh)
        .result
        .unwrap()
    else {
        panic!("fresh document")
    };
    let empty = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(10, &page.document, vec![set(id, "")]),
    );
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = empty.result.unwrap()
    else {
        panic!("explicit empty string changes authored metadata")
    };
    expected.timeline.captions.cues[0].style.text.font = String::new();
    assert_eq!(fixture.app.root_project(), &expected);
    let mut read = request(11);
    read.document = Some(document.clone());
    read.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    let Outcome::CaptionInspection(page) = exchange(&mut fixture, &send, &replies, read)
        .result
        .unwrap()
    else {
        panic!("empty metadata")
    };
    assert_eq!(
        page.captions[0].font,
        Some(CaptionFontInfo {
            name: String::new(),
            name_truncated: false
        })
    );
    let at = Time::from_millis(500);
    let empty_frame =
        ct_engine::export::render_frame(fixture.app.root_project(), at, [320, 180], None).unwrap();
    assert!(
        empty_frame
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 180 && p[1] > 180 && p[2] > 180),
        "actual visible caption glyphs"
    );
    let default_font = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            12,
            &document,
            vec![set(id, ct_model::annotation::DEFAULT_FONT)],
        ),
    );
    assert!(
        matches!(
            default_font.result,
            Ok(Outcome::Edited { changed: true, .. })
        ),
        "same rendering is not literal metadata equality"
    );
    expected.timeline.captions.cues[0].style.text.font = ct_model::annotation::DEFAULT_FONT.into();
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        ct_engine::export::render_frame(fixture.app.root_project(), at, [320, 180], None).unwrap(),
        empty_frame
    );
    fixture.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
