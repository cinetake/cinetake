//! Real authenticated MCP/pipe add -> inspect -> remove -> Undo with stable IDs.
use super::*;

#[test]
fn actual_mcp_caption_creation_inspection_removal_retry_and_undo_are_atomic() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            "WEBVTT\r\n\r\nkept-id\r\n00:00:00.100 --> 00:00:00.500 align:start\r\nUnchanged imported cue\r\n",
            ct_model::captions::CaptionFormat::WebVtt).unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    });
    let original = fixture.app.root_project().clone();
    let kept = original.timeline.captions.cues[0].id;
    fixture.app.state.timeline.captions.selected = Some(kept);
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
    for name in ["add_caption", "remove_caption"] {
        assert!(
            properties["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
    }
    assert_eq!(properties["start"]["type"], "string");
    assert_eq!(properties["end"]["type"], "string");
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(info) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("Inspect must supply authority");
    };
    let start = Time::from_millis(750) + Time(7);
    let end = start + Time::from_millis(1);
    let text = " New literal <cue> \n界 ";
    let mut add = request(2);
    add.document = Some(info.document);
    add.command = Command::EditBatch {
        operations: vec![protocol::Edit::AddCaption {
            start: protocol::I64(start.ticks()),
            end: protocol::I64(end.ticks()),
            text: text.into(),
        }],
    };
    send.send(lines(&[call(3, &add)])).unwrap();
    let added = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = added.result.as_ref().unwrap()
    else {
        panic!("new cue expected");
    };
    let protocol::EditResult::AddCaption { caption: created } = &operations[0] else {
        panic!("created ID expected");
    };
    let id = *created;
    assert_ne!(id.0, kept.0);
    let with_new = fixture.app.root_project().clone();
    let mut captions = request(3);
    captions.document = Some(document.clone());
    captions.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(4, &captions)])).unwrap();
    let Outcome::CaptionInspection(page) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("accepted local caption page expected");
    };
    assert_eq!(page.count, U64(2));
    let cue = page.captions.iter().find(|cue| cue.id == id).unwrap();
    assert_eq!((cue.start.0, cue.end.0), (start.ticks(), end.ticks()));
    assert_eq!(cue.text, text);
    assert!(!cue.has_fade && !cue.has_typewriter && !cue.text_truncated);
    send.send(lines(&[call(5, &add)])).unwrap();
    assert_eq!(
        typed(&answer(&mut fixture, &replies)),
        added,
        "retry must not allocate another ID"
    );
    assert_eq!(fixture.app.root_project(), &with_new);
    let mut remove = request(4);
    remove.document = Some(page.document);
    remove.command = Command::EditBatch {
        operations: vec![protocol::Edit::RemoveCaption { caption: id }],
    };
    send.send(lines(&[call(6, &remove)])).unwrap();
    let removed = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = removed.result.as_ref().unwrap()
    else {
        panic!("existing cue removal expected");
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::RemoveCaption { caption: id }]
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.state.timeline.captions.selected, Some(kept));
    let mut undo = request(5);
    undo.document = Some(document.clone());
    undo.command = Command::Undo {};
    send.send(lines(&[call(7, &undo)])).unwrap();
    let Outcome::History {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("one removal Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &with_new);
    let mut undo_add = request(6);
    undo_add.document = Some(document);
    undo_add.command = Command::Undo {};
    send.send(lines(&[call(8, &undo_add)])).unwrap();
    assert!(matches!(
        typed(&answer(&mut fixture, &replies)).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let undo_id = fixture.app.doc.editor.undo_id();
    let redo_id = fixture.app.doc.editor.redo_id();
    send.send(lines(&[call(9, &remove)])).unwrap();
    assert_eq!(
        typed(&answer(&mut fixture, &replies)),
        removed,
        "old removal retry is its receipt, not fresh work"
    );
    assert_eq!(
        (
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        (undo_id, redo_id)
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.state.timeline.captions.selected, Some(kept));
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    fixture.close();
}
