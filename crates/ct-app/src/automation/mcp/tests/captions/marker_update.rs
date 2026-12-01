//! Actual authenticated MCP/pipe manual-marker update and ordinary history.
use super::*;

#[test]
fn actual_mcp_manual_marker_inspect_update_retry_noop_undo_and_reopen_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let id = ct_model::MarkerId(200);
    let imported =
        "WEBVTT\r\n\r\nkept\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nUnchanged caption\r\n";
    let source = fixture.path("marker-update-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.markers = vec![
            ct_model::Marker {
                id,
                time: Time::from_millis(100) + Time(7),
                label: "Old literal marker".into(),
            },
            ct_model::Marker {
                id: ct_model::MarkerId(201),
                time: Time::from_millis(800) + Time(3),
                label: "Other marker".into(),
            },
        ];
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
        project.timeline.tracks[0].clips[0]
            .markers
            .push(ct_model::ClipMarker {
                id,
                source_time: Time::from_millis(50),
                label: "Source namesake".into(),
            });
    });
    fixture.app.state.markers.selected = Some(ct_model::MarkerAddress {
        path: vec![],
        clip: None,
        id,
    });
    let original = fixture.app.root_project().clone();
    let selected = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    let marker_selection = fixture.app.state.markers.selected.clone();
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
            .contains(&json!("update_marker"))
    );
    assert_eq!(properties["marker"]["type"], "string");
    assert_eq!(properties["time"]["type"], "string");
    assert_eq!(properties["label"]["maxLength"], 4096);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(before) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("current focused markers expected");
    };
    assert_eq!(before.marker_count, U64(2));
    assert_eq!(before.markers[0].id.0, id.0);
    let time = Time::from_millis(1200) + Time(7);
    let label = " Literal <&\"界>\nSecond line ";
    let mut edit = request(2);
    edit.document = Some(before.document);
    edit.command = Command::EditBatch {
        operations: vec![protocol::Edit::UpdateMarker {
            marker: U64(id.0),
            time: protocol::I64(time.ticks()),
            label: label.into(),
        }],
    };
    send.send(lines(&[call(3, &edit)])).unwrap();
    let changed = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one manual marker update expected");
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::UpdateMarker { marker: U64(id.0) }]
    );
    let mut expected = original.clone();
    expected.timeline.move_marker(id, time).unwrap();
    expected.timeline.rename_marker(id, label).unwrap();
    assert_eq!(fixture.app.root_project(), &expected);
    let undo_id = fixture.app.doc.editor.undo_id();
    send.send(lines(&[call(4, &edit)])).unwrap();
    assert_eq!(typed(&answer(&mut fixture, &replies)), changed);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut noop = edit.clone();
    noop.sequence = U64(3);
    noop.document = Some(document.clone());
    send.send(lines(&[call(5, &noop)])).unwrap();
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("identical time and label must be a no-op");
    };
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut inspect_after = request(4);
    inspect_after.document = Some(document);
    inspect_after.command = inspect.command;
    send.send(lines(&[call(6, &inspect_after)])).unwrap();
    let Outcome::Inspection(after) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("updated marker page expected");
    };
    assert_eq!(after.markers[1].id.0, id.0);
    assert_eq!(after.markers[1].time.0, time.ticks());
    assert_eq!(after.markers[1].label, label);
    let saved = fixture.path("updated-manual-marker.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(5);
    undo.document = Some(after.document);
    undo.command = Command::Undo {};
    send.send(lines(&[call(7, &undo)])).unwrap();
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
    assert_eq!(fixture.app.state.markers.selected, marker_selection);
    assert_eq!(fixture.app.state.selection, selected);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    assert_eq!(std::fs::read(&source).unwrap(), imported.as_bytes());
    fixture.close();
}
