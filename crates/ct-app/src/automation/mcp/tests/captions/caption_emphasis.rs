//! Accepted caption font flags via the same real authenticated service and reader.
use super::*;
use crate::automation::protocol::{CaptionEmphasis, Edit, EditResult};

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
fn set(id: ct_model::captions::CaptionId, bold: bool, italic: bool) -> Edit {
    Edit::SetCaptionEmphasis {
        caption: U64(id.0),
        bold,
        italic,
    }
}

#[test]
fn actual_mcp_caption_emphasis_read_set_retry_noop_rollback_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.captions = ct_model::captions::CaptionTrack::parse("WEBVTT\n\nname\n00:00:00.100 --> 00:00:01.000 align:start\nLiteral cue\n\nsecond\n00:00:01.100 --> 00:00:02.000\nOther cue\n", ct_model::captions::CaptionFormat::WebVtt).unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.style.text.italic = true;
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
        page.captions[0].emphasis,
        Some(CaptionEmphasis {
            bold: false,
            italic: true
        })
    );
    let change = edit(3, &initial.document, vec![set(id, true, false)]);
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
        &vec![EditResult::SetCaptionEmphasis { caption: U64(id.0) }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.captions.cues[0].style.text.bold = true;
    expected.timeline.captions.cues[0].style.text.italic = false;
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
        page.captions[0].emphasis,
        Some(CaptionEmphasis {
            bold: true,
            italic: false
        })
    );
    let undo = fixture.app.doc.editor.undo_id();
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(5, &document, vec![set(id, true, false)])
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
                set(id, false, true),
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
    let path = fixture.path("caption-emphasis.ctproj");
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
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
