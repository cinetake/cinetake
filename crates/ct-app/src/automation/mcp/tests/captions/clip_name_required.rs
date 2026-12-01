//! Real malformed MCP calls cannot clear a name or consume the service sequence.
use super::*;
use crate::automation::protocol::{Edit, EditResult};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    send.send(lines(&[call(100, request)])).unwrap();
    typed(&answer(fixture, replies))
}

#[test]
fn actual_mcp_missing_clip_name_refuses_before_null_clear_retry_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let clip = fixture.clip;
    fixture.app.doc.editor.apply_untracked(|project| {
        project
            .timeline
            .tracks
            .iter_mut()
            .flat_map(|track| &mut track.clips)
            .find(|item| item.id == clip)
            .unwrap()
            .name = Some("Keep this saved clip name".into());
    });
    fixture.app.set_selection(vec![clip]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let original = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut fixture, &replies);
    let items = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    let conditions = items["allOf"].as_array().unwrap();
    let matching: Vec<_> = conditions
        .iter()
        .filter(|condition| condition["if"]["properties"]["edit"]["const"] == "rename_clip")
        .collect();
    assert_eq!(matching.len(), 1);
    let schema = &matching[0]["then"];
    assert_eq!(schema["required"], json!(["edit", "clip", "name"]));
    assert_eq!(
        schema["properties"]["name"]["type"],
        json!(["string", "null"])
    );
    assert_eq!(schema["properties"]["name"]["maxLength"], 4096);
    assert_eq!(schema["additionalProperties"], false);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(info) = exchange(&mut fixture, &send, &replies, &inspect)
        .result
        .unwrap()
    else {
        panic!("current document reference expected");
    };
    let mut clear = request(2);
    clear.document = Some(info.document);
    clear.command = Command::EditBatch {
        operations: vec![Edit::RenameClip {
            clip: U64(clip.0),
            name: None,
        }],
    };
    for malformed in [
        json!({"edit":"rename_clip","clip":clip.0.to_string()}),
        json!({"edit":"rename_clip","clip":clip.0.to_string(),"name":false}),
        json!({"edit":"rename_clip","clip":clip.0.to_string(),"name":null,"extra":true}),
    ] {
        let mut message = call(20, &clear);
        message["params"]["arguments"]["command"]["operations"] = json!([malformed]);
        send.send(lines(&[message])).unwrap();
        let refused = answer(&mut fixture, &replies);
        assert_eq!(refused["error"]["code"], -32602);
        assert!(refused.get("result").is_none());
        assert_eq!(fixture.app.root_project(), &original);
        assert_eq!(
            (
                fixture.app.doc.editor.revision(),
                fixture.app.doc.editor.undo_id(),
                fixture.app.doc.editor.redo_id(),
                fixture.app.doc.is_dirty()
            ),
            history
        );
        assert_eq!(
            (
                fixture.app.state.selection.clone(),
                fixture.app.state.playhead,
                fixture.app.state.timeline.range
            ),
            ui
        );
    }
    // Reusing sequence2 succeeds: malformed calls never reached the service ledger.
    let changed = exchange(&mut fixture, &send, &replies, &clear);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("explicit null must remain a valid clear");
    };
    assert_eq!(
        operations,
        &vec![EditResult::RenameClip { clip: U64(clip.0) }]
    );
    let mut expected = original.clone();
    expected
        .timeline
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
        .find(|item| item.id == clip)
        .unwrap()
        .name = None;
    assert_eq!(fixture.app.root_project(), &expected);
    let changed_history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    assert_eq!(exchange(&mut fixture, &send, &replies, &clear), changed);
    let mut noop = clear.clone();
    noop.sequence = U64(3);
    noop.document = Some(document.clone());
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty()
        ),
        changed_history
    );
    let mut undo = request(4);
    undo.document = Some(document.clone());
    undo.command = Command::Undo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    assert!(fixture.app.doc.editor.can_redo());
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
