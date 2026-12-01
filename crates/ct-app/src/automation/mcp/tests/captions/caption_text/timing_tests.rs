//! Existing authenticated service/MCP route, exact retiming and receipt reuse.
use super::*;

#[test]
fn actual_mcp_caption_inspect_retime_retry_noop_undo_and_reopen_preserve_metadata() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nOriginal <caption>\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther cue\r\n";
    let source = fixture.path("timing-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.style.text.bold = true;
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    });
    let original = fixture.app.root_project().clone();
    let id = original.timeline.captions.cues[0].id;
    fixture.app.state.timeline.captions.selected = Some(id);
    let selected = fixture.app.state.selection.clone();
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
    let properties = &tool["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"]["properties"];
    assert!(
        properties["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("update_caption_timing"))
    );
    for key in ["caption", "start", "end"] {
        assert_eq!(properties[key]["type"], "string");
    }
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(info) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("Inspect supplies current authority");
    };
    let mut captions = request(2);
    captions.document = Some(info.document);
    captions.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(3, &captions)])).unwrap();
    let Outcome::CaptionInspection(page) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("accepted local cue page expected");
    };
    assert_eq!(page.captions[0].id.0, id.0);
    let start = Time::from_millis(1200) + Time(7);
    let end = Time::from_millis(2000) + Time(7);
    let mut retime = request(3);
    retime.document = Some(page.document);
    retime.command = Command::EditBatch {
        operations: vec![protocol::Edit::UpdateCaptionTiming {
            caption: U64(id.0),
            start: protocol::I64(start.ticks()),
            end: protocol::I64(end.ticks()),
        }],
    };
    send.send(lines(&[call(4, &retime)])).unwrap();
    let changed = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one retiming expected");
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::UpdateCaptionTiming { caption: U64(id.0) }]
    );
    let mut expected = original.clone();
    let cue = expected.timeline.captions.cue_mut(id).unwrap();
    cue.start = start;
    cue.end = end;
    expected.timeline.captions.sort();
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "curves, import fields, other cues and clips remain exact"
    );
    let undo_id = fixture.app.doc.editor.undo_id();
    send.send(lines(&[call(5, &retime)])).unwrap();
    assert_eq!(typed(&answer(&mut fixture, &replies)), changed);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut noop = retime.clone();
    noop.sequence = U64(4);
    noop.document = Some(document.clone());
    send.send(lines(&[call(6, &noop)])).unwrap();
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("same exact timing must be a no-op");
    };
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut inspect_after = request(5);
    inspect_after.document = Some(document);
    inspect_after.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(7, &inspect_after)])).unwrap();
    let Outcome::CaptionInspection(after) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("retimed page expected");
    };
    assert_eq!(after.captions[1].id.0, id.0);
    assert_eq!(
        (after.captions[1].start.0, after.captions[1].end.0),
        (start.ticks(), end.ticks())
    );
    assert!(after.captions[1].has_fade && after.captions[1].has_typewriter);
    assert_eq!(after.captions[1].text, "Original <caption>");
    let saved = fixture.path("retimed-caption.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(6);
    undo.document = Some(after.document);
    undo.command = Command::Undo {};
    send.send(lines(&[call(8, &undo)])).unwrap();
    assert!(matches!(
        typed(&answer(&mut fixture, &replies)).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(fixture.app.state.timeline.captions.selected, Some(id));
    assert_eq!(fixture.app.state.selection, selected);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    assert_eq!(std::fs::read(&source).unwrap(), imported.as_bytes());
    fixture.close();
}
