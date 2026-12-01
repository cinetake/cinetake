//! One real MCP/pipe batch composes track naming and both independent flags.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, TrackName};
use ct_model::{Track, TrackId};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(fixture, replies))
}

fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
}

#[test]
fn actual_mcp_track_flags_mixed_batch_read_retry_noop_rollback_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let id = U64(9_007_199_254_740_993);
    let locked = U64(77);
    fixture.app.doc.editor.apply_untracked(|project| {
        let track = &mut project.timeline.tracks[0];
        track.id = TrackId(id.0);
        track.name = Some("Original track".into());
        track.height = Some(96);
        track.volume = 0.75;
        track.camera_exempt = true;
        let mut other = Track::new(TrackId(locked.0));
        other.name = Some("Locked empty track".into());
        other.locked = true;
        project.timeline.tracks.push(other);
        project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900) + Time(7),
            "Manual caption stays exact".into(),
        );
    });
    fixture.app.set_selection(vec![fixture.clip]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    let original = fixture.app.root_project().clone();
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
    let schema = answer(&mut fixture, &replies);
    let item = &schema["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    for (tag, field) in [("set_track_muted", "muted"), ("set_track_hidden", "hidden")] {
        assert!(
            item["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(tag))
        );
        assert_eq!(item["properties"][field]["type"], "boolean");
        assert!(item["allOf"].as_array().unwrap().iter().any(|condition| {
            condition["if"]["properties"]["edit"]["const"] == tag
                && condition["then"]["required"] == json!(["track", field])
                && condition["then"]["additionalProperties"] == false
        }));
    }
    assert_eq!(item["properties"]["track"]["type"], "string");
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(before) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("bootstrap current document expected");
    };
    let changed_request = edit(
        2,
        &before.document,
        vec![
            Edit::RenameTrack {
                track: id,
                name: TrackName::Name("Literal <& track> 界".into()),
            },
            Edit::SetTrackMuted {
                track: id,
                muted: true,
            },
            Edit::SetTrackHidden {
                track: id,
                hidden: true,
            },
        ],
    );
    let changed = exchange(&mut fixture, &send, &replies, changed_request.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one combined track edit expected");
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::RenameTrack { track: id },
            EditResult::SetTrackMuted { track: id },
            EditResult::SetTrackHidden { track: id },
        ]
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].name = Some("Literal <& track> 界".into());
    expected.timeline.tracks[0].muted = true;
    expected.timeline.tracks[0].hidden = true;
    assert_eq!(fixture.app.root_project(), &expected);
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, changed_request),
        changed
    );
    let noop = edit(
        3,
        document,
        vec![
            Edit::SetTrackMuted {
                track: id,
                muted: true,
            },
            Edit::SetTrackHidden {
                track: id,
                hidden: true,
            },
        ],
    );
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    let mut page = request(4);
    page.document = Some(document.clone());
    page.command = Command::InspectTracks {
        offset: U64(0),
        limit: 1,
    };
    let Outcome::TracksInfo { inspection } = exchange(&mut fixture, &send, &replies, page.clone())
        .result
        .unwrap()
    else {
        panic!("focused track readback expected");
    };
    assert_eq!(inspection.track_count, U64(2));
    assert_eq!(inspection.next_offset, Some(U64(1)));
    assert_eq!(inspection.tracks.len(), 1);
    assert_eq!(inspection.tracks[0].id, id);
    assert_eq!(inspection.tracks[0].track_index, U64(0));
    assert_eq!(
        inspection.tracks[0].name.as_deref(),
        Some("Literal <& track> 界")
    );
    assert!(inspection.tracks[0].muted && inspection.tracks[0].hidden);
    page.sequence = U64(5);
    page.command = Command::InspectTracks {
        offset: U64(1),
        limit: 1,
    };
    let Outcome::TracksInfo { inspection } = exchange(&mut fixture, &send, &replies, page)
        .result
        .unwrap()
    else {
        panic!("locked empty tracks remain readable");
    };
    assert_eq!(inspection.tracks[0].id, locked);
    assert!(inspection.tracks[0].locked);
    assert!(!inspection.tracks[0].muted && !inspection.tracks[0].hidden);
    assert_eq!(inspection.tracks[0].clip_count, U64(0));
    assert_eq!(inspection.next_offset, None);
    let stale = edit(
        6,
        &before.document,
        vec![Edit::SetTrackMuted {
            track: id,
            muted: false,
        }],
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, stale)
            .result
            .unwrap_err()
            .code,
        protocol::Code::StaleDocument
    );
    let locked_noop = edit(
        7,
        document,
        vec![Edit::SetTrackMuted {
            track: locked,
            muted: false,
        }],
    );
    let failure = exchange(&mut fixture, &send, &replies, locked_noop)
        .result
        .unwrap_err();
    assert_eq!(failure.code, protocol::Code::Locked);
    assert_eq!(failure.operation, Some(0));
    let rollback = edit(
        8,
        document,
        vec![
            Edit::SetTrackMuted {
                track: id,
                muted: false,
            },
            Edit::SetTrackHidden {
                track: locked,
                hidden: true,
            },
        ],
    );
    let failure = exchange(&mut fixture, &send, &replies, rollback)
        .result
        .unwrap_err();
    assert_eq!(failure.code, protocol::Code::Locked);
    assert_eq!(failure.operation, Some(1));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty(),
        ),
        history
    );
    let saved = fixture.path("track-flags.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(9);
    undo.document = Some(document.clone());
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one Undo must restore the whole mixed batch");
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let mut redo = request(10);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(fixture.app.state.selection, selected);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
