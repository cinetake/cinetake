//! Actual authenticated MCP saved gain edit with the existing typed service.
use super::*;
use crate::automation::protocol::{Edit, EditResult, I64, TrackGain};
use ct_model::TrackId;

#[test]
fn actual_mcp_track_gain_set_retry_noop_stale_undo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let target = U64(9_007_199_254_740_993);
    fixture.app.doc.editor.apply_untracked(|project| {
        let track = &mut project.timeline.tracks[0];
        track.id = TrackId(target.0);
        track.name = Some("Stored gain fixture".into());
        track.volume = 1.0;
        track.muted = false;
        track.height = Some(96);
        track.ducking = Some(ct_model::audio::Ducking::default());
    });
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
        ["operations"]["items"];
    assert!(
        schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_track_gain"))
    );
    assert_eq!(schema["properties"]["gain_millidb"]["type"], "string");
    let conditions = schema["allOf"].as_array().unwrap();
    for existing in ["rename_track", "set_track_muted", "set_track_hidden"] {
        assert!(
            conditions
                .iter()
                .any(|rule| rule["if"]["properties"]["edit"]["const"] == existing
                    && rule["then"]["additionalProperties"] == false)
        );
    }
    let rule = conditions
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_track_gain")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["track", "gain_millidb"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("initial current reference expected")
    };
    assert_eq!(initial.clips[0].track, target);
    let stale = initial.document.clone();
    let set = command(
        2,
        initial.document,
        Command::EditBatch {
            operations: vec![Edit::SetTrackGain {
                track: target,
                gain_millidb: I64(-6000),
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
        panic!("existing whole-track gain edit expected")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![EditResult::SetTrackGain { track: target }]
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].volume = ct_model::audio::db_to_gain(-6.0);
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "only volume changes; mute/ducking/envelopes/clocks remain exact"
    );
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, set),
        reply,
        "exact retry is the original receipt, not a second gain action"
    );
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            3,
            document,
            Command::EditBatch {
                operations: vec![Edit::SetTrackGain {
                    track: target,
                    gain_millidb: I64(-6000),
                }],
            },
        ),
    )
    .result
    .unwrap()
    else {
        panic!("equal resulting gain must be no-op")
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
                4,
                stale,
                Command::EditBatch {
                    operations: vec![Edit::SetTrackGain {
                        track: target,
                        gain_millidb: I64(0)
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
    let saved = fixture.path("mcp-track-gain.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let Outcome::History {
        document: undone_document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(5, document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one saved gain Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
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
    // Join the independently implemented edit and stored-value read through the
    // actual authenticated service, retaining both original one-Undo assertions.
    let Outcome::History {
        document: redone_document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(6, undone_document, Command::Redo {}),
    )
    .result
    .unwrap()
    else {
        panic!("gain Redo must restore the changed saved value")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    let after_redo = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    let Outcome::TracksInfo { inspection } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            7,
            redone_document,
            Command::InspectTracks {
                offset: U64(0),
                limit: 1,
            },
        ),
    )
    .result
    .unwrap() else {
        panic!("the actual stored gain must be readable after the edit")
    };
    assert_eq!(inspection.tracks[0].id, target);
    assert_eq!(
        inspection.tracks[0].gain,
        Some(TrackGain::from_saved(expected.timeline.tracks[0].volume))
    );
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
        ),
        after_redo,
        "stored-value read does not alter the successful edit history"
    );
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            command(8, inspection.document, Command::Undo {})
        )
        .result
        .unwrap(),
        Outcome::History { changed: true, .. }
    ));
    assert_eq!(fixture.app.root_project(), &original);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
