//! Authenticated MCP target/partner speed edit and exact stored-clock readback.
use super::*;
use crate::automation::{
    edits::clip_speed_api_tests::{DECLARED_BYTES, install},
    protocol::{ClipSourceClock, ClipSourceLength, I64, Inspection},
};
use ct_model::{ClipId, Speed};

fn inspect(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: u64,
    document: Option<DocumentRef>,
) -> Inspection {
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    let mut req = request(sequence);
    req.document = document;
    req.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(page) = exchange(fixture, send, replies, req).result.unwrap() else {
        panic!("stored source-clock inspection expected")
    };
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty()
        ),
        history
    );
    page
}
fn set(sequence: u64, document: DocumentRef, id: ClipId, ppm: u64) -> Request {
    command(
        sequence,
        document,
        Command::EditBatch {
            operations: vec![protocol::Edit::SetClipSpeed {
                clip: U64(id.0),
                speed_ppm: U64(ppm),
            }],
        },
    )
}

#[test]
fn actual_mcp_clip_speed_partner_set_read_retry_noop_stale_undo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let source = fixture.path("declared-mcp-speed.bin");
    let (first, partner, selected) = install(&mut fixture.app, &source);
    let original = fixture.app.root_project().clone();
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
    let rate = fixture.app.frame_rate();
    let mut expected = original.clone();
    let group = crate::ui::speed::with_partners(&expected.timeline, &[first]);
    expected
        .timeline
        .set_speed(&group, Speed::from_ppm(2_000_000), Some(rate))
        .unwrap();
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
            .contains(&json!("set_clip_speed"))
    );
    assert_eq!(schema["properties"]["speed_ppm"]["type"], "string");
    assert_eq!(
        schema["properties"]["speed_ppm"]["pattern"],
        "^(?:[1-9][0-9]{5,6}|10000000)$"
    );
    let conditions = schema["allOf"].as_array().unwrap();
    for existing in ["rename_track", "set_track_muted", "set_track_hidden"] {
        assert!(
            conditions
                .iter()
                .any(|rule| rule["if"]["properties"]["edit"]["const"] == existing
                    && rule["then"]["additionalProperties"] == false)
        );
    }
    let speed_rule = conditions
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_speed")
        .unwrap();
    assert_eq!(speed_rule["then"]["required"], json!(["clip", "speed_ppm"]));
    assert_eq!(speed_rule["then"]["additionalProperties"], false);
    let initial = inspect(&mut fixture, &send, &replies, 1, None);
    assert_eq!(
        initial.selected_clips,
        vec![U64(selected.0)],
        "wire target never comes from selected Color clip"
    );
    let stale = initial.document.clone();
    let req = set(2, initial.document, first, 2_000_000);
    let reply = exchange(&mut fixture, &send, &replies, req.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("ordinary partner speed edit expected")
    };
    let document = document.clone();
    let [
        protocol::EditResult::SetClipSpeed {
            clip,
            speed_clips,
            speed_ppm,
        },
    ] = operations.as_slice()
    else {
        panic!("one speed receipt expected")
    };
    assert_eq!((*clip, *speed_ppm), (U64(first.0), U64(2_000_000)));
    assert_eq!(speed_clips.len(), 2);
    assert!(speed_clips.contains(&U64(first.0)) && speed_clips.contains(&U64(partner.0)));
    assert_eq!(fixture.app.root_project(), &expected);
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, req),
        reply,
        "identical retry reuses the same speed receipt"
    );
    let page = inspect(&mut fixture, &send, &replies, 3, Some(document));
    for id in [first, partner] {
        let row = page.clips.iter().find(|row| row.id == U64(id.0)).unwrap();
        assert_eq!(row.duration, I64(Time::from_millis(1000).ticks()));
        assert_eq!(
            row.source_clock,
            Some(ClipSourceClock {
                source_in: I64(Time::from_millis(400).ticks()),
                source_len: ClipSourceLength::Ticks(I64(Time::from_millis(4000).ticks())),
                speed_ppm: U64(2_000_000),
            })
        );
    }
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        set(4, page.document, first, 2_000_000),
    )
    .result
    .unwrap()
    else {
        panic!("all-member equality must remain no-op")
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
            set(5, stale, first, 1_000_000)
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
    let saved = fixture.path("mcp-clip-speed.ctproj");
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
        command(6, document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one complete speed Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let page = inspect(&mut fixture, &send, &replies, 7, Some(document));
    for id in [first, partner] {
        let row = page.clips.iter().find(|row| row.id == U64(id.0)).unwrap();
        assert_eq!(row.duration, I64(Time::from_millis(2000).ticks()));
        assert_eq!(row.source_clock.unwrap().speed_ppm, U64(1_000_000));
    }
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
    assert_eq!(std::fs::read(source).unwrap(), DECLARED_BYTES);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
