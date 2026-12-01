//! Existing real authenticated pipe/MCP route; visual reveal, not speech timing.
use super::*;

#[test]
fn actual_mcp_typewriter_set_clear_retry_noop_undo_and_reopen_preserve_fade_and_text() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nLiteral <caption>界\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther caption\r\n";
    let source = fixture.path("typewriter-import.vtt");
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
        cue.typewriter
            .as_mut()
            .unwrap()
            .reveal
            .shift(Time::from_millis(-10));
    });
    let original = fixture.app.root_project().clone();
    let id = original.timeline.captions.cues[0].id;
    fixture.app.state.timeline.captions.selected = Some(id);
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
    let properties = &tool["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"]["properties"];
    for name in ["set_caption_typewriter", "clear_caption_typewriter"] {
        assert!(
            properties["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
    }
    for field in ["caption", "duration"] {
        assert_eq!(properties[field]["type"], "string");
    }
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(info) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("current reference expected");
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
        panic!("accepted manual cues expected");
    };
    assert_eq!(page.captions[0].id.0, id.0);
    let duration = Time::from_millis(300) + Time(7);
    let span = Time::from_millis(800);
    let mut set = request(3);
    set.document = Some(page.document);
    set.command = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionTypewriter {
            caption: U64(id.0),
            duration: protocol::I64(duration.ticks()),
        }],
    };
    send.send(lines(&[call(4, &set)])).unwrap();
    let changed = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("explicit reveal replacement expected");
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::SetCaptionTypewriter { caption: U64(id.0) }]
    );
    let mut expected = original.clone();
    expected.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::with_reveal_duration(span, duration).unwrap());
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        fixture
            .app
            .project()
            .timeline
            .captions
            .cue(id)
            .unwrap()
            .typewriter
            .as_ref()
            .unwrap()
            .reveal
            .opacity
            .keyframes[1]
            .time,
        duration,
        "retain all seven fractional-ms ticks"
    );
    let undo_id = fixture.app.doc.editor.undo_id();
    send.send(lines(&[call(5, &set)])).unwrap();
    assert_eq!(typed(&answer(&mut fixture, &replies)), changed);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut noop = set.clone();
    noop.sequence = U64(4);
    noop.document = Some(document.clone());
    send.send(lines(&[call(6, &noop)])).unwrap();
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("equal complete reveal must not create history");
    };
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut inspect_after = request(5);
    inspect_after.document = Some(document);
    inspect_after.command = captions.command;
    send.send(lines(&[call(7, &inspect_after)])).unwrap();
    let Outcome::CaptionInspection(after) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("updated accepted page expected");
    };
    assert!(after.captions[0].has_fade && after.captions[0].has_typewriter);
    assert_eq!(after.captions[0].text, "Literal <caption>界");
    let saved = fixture.path("caption-typewriter.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut clear = request(6);
    clear.document = Some(after.document);
    clear.command = Command::EditBatch {
        operations: vec![protocol::Edit::ClearCaptionTypewriter { caption: U64(id.0) }],
    };
    send.send(lines(&[call(8, &clear)])).unwrap();
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("reveal clear expected");
    };
    assert_eq!(
        operations,
        vec![protocol::EditResult::ClearCaptionTypewriter { caption: U64(id.0) }]
    );
    let mut cleared = expected.clone();
    cleared.timeline.captions.cue_mut(id).unwrap().typewriter = None;
    assert_eq!(fixture.app.root_project(), &cleared);
    let undo_id = fixture.app.doc.editor.undo_id();
    let mut clear_noop = clear.clone();
    clear_noop.sequence = U64(7);
    clear_noop.document = Some(document);
    send.send(lines(&[call(9, &clear_noop)])).unwrap();
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("None clear is a true no-op");
    };
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut undo = request(8);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    send.send(lines(&[call(10, &undo)])).unwrap();
    let Outcome::History {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("one clear Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &expected);
    let mut undo_set = request(9);
    undo_set.document = Some(document);
    undo_set.command = Command::Undo {};
    send.send(lines(&[call(11, &undo_set)])).unwrap();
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
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    assert_eq!(std::fs::read(&source).unwrap(), imported.as_bytes());
    fixture.close();
}
