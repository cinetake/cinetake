//! Actual inspect_captions -> literal edit -> exact retry/no-op -> one Undo.
use super::*;

#[test]
fn actual_mcp_caption_text_edit_retry_noop_and_undo_preserve_every_other_field() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nOriginal caption\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther cue\r\n";
    let source = fixture.path("generated-caption-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
        cue.style.text.bold = true;
    });
    let original = fixture.app.root_project().clone();
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tool = answer(&mut fixture, &replies);
    let operations = &tool["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"];
    assert!(
        operations["items"]["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("update_caption_text"))
    );
    assert_eq!(
        operations["items"]["properties"]["caption"]["type"],
        "string"
    );
    assert_eq!(operations["maxItems"], 64);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(inspected) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("Inspect reference required");
    };
    let mut captions = request(2);
    captions.document = Some(inspected.document);
    captions.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(3, &captions)])).unwrap();
    let Outcome::CaptionInspection(page) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("caption inspection expected");
    };
    assert_eq!(page.count, U64(2));
    let id = page.captions[0].id;
    let text = "Explicit literal <text> & \"界\"\nSecond line";
    let mut expected = original.clone();
    expected
        .timeline
        .captions
        .cue_mut(ct_model::captions::CaptionId(id.0))
        .unwrap()
        .text = text.into();
    let mut edit = request(3);
    edit.document = Some(page.document);
    edit.command = Command::EditBatch {
        operations: vec![protocol::Edit::UpdateCaptionText {
            caption: id,
            text: text.into(),
        }],
    };
    send.send(lines(&[call(4, &edit)])).unwrap();
    let first = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = first.result.as_ref().unwrap()
    else {
        panic!("one changed caption edit expected");
    };
    let after = document.clone();
    assert_eq!(
        operations,
        &vec![protocol::EditResult::UpdateCaptionText { caption: id }]
    );
    assert_eq!(fixture.app.root_project(), &expected);
    let undo_id = fixture.app.doc.editor.undo_id();
    send.send(lines(&[call(5, &edit)])).unwrap();
    assert_eq!(typed(&answer(&mut fixture, &replies)), first);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut noop = edit.clone();
    noop.sequence = U64(4);
    noop.document = Some(after);
    send.send(lines(&[call(6, &noop)])).unwrap();
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("same text must be an actual no-op");
    };
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut undo = request(5);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    send.send(lines(&[call(7, &undo)])).unwrap();
    let Outcome::History {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("one Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let mut restored = request(6);
    restored.document = Some(document);
    restored.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(8, &restored)])).unwrap();
    let Outcome::CaptionInspection(page) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("restored captions expected");
    };
    assert_eq!(page.captions[0].text, "Original caption");
    assert!(page.captions[0].has_fade && page.captions[0].has_typewriter);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(fixture.app.state.playhead, playhead);
    assert_eq!(fixture.app.state.timeline.range, range);
    assert_eq!(std::fs::read(&source).unwrap(), imported.as_bytes());
    fixture.close();
}

#[path = "caption_text/cue_tests.rs"]
mod cue_tests;

#[path = "caption_text/timing_tests.rs"]
mod timing_tests;

#[path = "caption_text/fade_tests.rs"]
mod fade_tests;

#[path = "caption_text/typewriter_tests.rs"]
mod typewriter_tests;

#[path = "caption_text/color_tests.rs"]
mod color_tests;
