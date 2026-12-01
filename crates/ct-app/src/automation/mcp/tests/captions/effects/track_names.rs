//! Real authenticated MCP set/read/retry flow; no renderer or source I/O needed.
use super::*;
use crate::automation::protocol::{TrackName, TracksInspection};

fn tracks(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: u64,
    document: DocumentRef,
) -> TracksInspection {
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    let reply = exchange(
        fixture,
        send,
        replies,
        command(
            sequence,
            document,
            Command::InspectTracks {
                offset: U64(0),
                limit: 64,
            },
        ),
    );
    let Outcome::TracksInfo { inspection } = reply.result.unwrap() else {
        panic!("focused saved track inspection expected")
    };
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    inspection
}

#[test]
fn actual_mcp_track_name_set_read_retry_noop_stale_undo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let original = fixture.app.root_project().clone();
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
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"]["properties"];
    assert!(
        schema["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("rename_track"))
    );
    assert_eq!(schema["name"]["type"], json!(["string", "null"]));
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(info) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("initial current reference expected")
    };
    let initial = tracks(&mut fixture, &send, &replies, 2, info.document);
    assert_eq!(initial.track_count, U64(1));
    assert_eq!(initial.tracks.len(), 1);
    let target = initial.tracks[0].id;
    assert_eq!(target, U64(original.timeline.tracks[0].id.0));
    assert_eq!(initial.tracks[0].name, None);
    let stale = initial.document.clone();
    let name = "  Literal <track>&界\n  ";
    let set = command(
        3,
        initial.document,
        Command::EditBatch {
            operations: vec![protocol::Edit::RenameTrack {
                track: target,
                name: TrackName::Name(name.into()),
            }],
        },
    );
    let reply = exchange(&mut fixture, &send, &replies, set.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("literal track rename expected")
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::RenameTrack { track: target }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.tracks[0].name = Some(name.into());
    assert_eq!(fixture.app.root_project(), &expected);
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, set),
        reply,
        "exact retry reuses one receipt and one history edit"
    );
    let named = tracks(&mut fixture, &send, &replies, 4, document);
    assert_eq!(named.tracks[0].id, target);
    assert_eq!(named.tracks[0].name.as_deref(), Some(name));
    assert!(!named.tracks[0].name_truncated);
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            5,
            named.document,
            Command::EditBatch {
                operations: vec![protocol::Edit::RenameTrack {
                    track: target,
                    name: TrackName::Name(name.into()),
                }],
            },
        ),
    )
    .result
    .unwrap()
    else {
        panic!("same literal name is an admitted no-op")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            command(
                6,
                stale,
                Command::EditBatch {
                    operations: vec![protocol::Edit::RenameTrack {
                        track: target,
                        name: TrackName::None
                    }]
                }
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let saved = fixture.path("mcp-track-name.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(7, document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one existing Undo restores the complete original project")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let restored = tracks(&mut fixture, &send, &replies, 8, document);
    assert_eq!(restored.tracks[0].name, None);
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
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
