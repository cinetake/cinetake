//! Constant position through the real authenticated MCP/pipe and existing actor.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::{Clip, ClipSource, Group, Timeline};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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
    let mut req = request(sequence);
    req.document = Some(document.clone());
    req.command = Command::EditBatch { operations };
    req
}
fn set(clip: ct_model::ClipId, x: i64, y: i64) -> Edit {
    Edit::SetClipPosition {
        clip: U64(clip.0),
        x_millipixels: I64(x),
        y_millipixels: I64(y),
    }
}
fn history(fixture: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    )
}

#[test]
fn actual_mcp_clip_position_write_args_quantization_retry_noop_locks_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    let mut partner = None;
    let mut group_id = None;
    let mut child_id = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        project.timeline.add_track(2);
        let picture = || {
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([50, 30, 10, 255]),
                Time::ZERO,
                None,
            )
        };
        let second = project.timeline.insert_clip(1, picture()).unwrap();
        partner = Some(second);
        project.timeline.link_clips(&[first, second]).unwrap();
        let mut child = Timeline::with_tracks(1);
        child_id = Some(child.insert_clip(0, picture()).unwrap());
        group_id = Some(
            project
                .timeline
                .insert_clip(
                    2,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[2].locked = true;
        project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900) + Time(7),
            "Unchanged manual lane".into(),
        );
        let at = project.timeline.find(first).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.name = Some("Constant picture".into());
        clip.transform
            .scale
            .set_at(Time::from_millis(77), 1.25, true);
        clip.transform
            .rotation
            .set_at(Time::from_millis(91), 7.0, true);
        clip.audio.volume.set_at(Time::from_millis(101), 0.75, true);
    });
    let partner = partner.unwrap();
    let group = group_id.unwrap();
    let child = child_id.unwrap();
    // Normal Undo/Redo restores the linked edit selection as a whole.
    fixture.app.set_selection(vec![partner, first]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let original = fixture.app.root_project().clone();
    let initial_history = history(&fixture);
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    let exchanges = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&exchanges);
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
                |request| {
                    observed.fetch_add(1, Ordering::SeqCst);
                    client.exchange(request)
                },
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
            .contains(&json!("set_clip_position"))
    );
    assert_eq!(schema["properties"]["x_millipixels"]["type"], "string");
    assert_eq!(schema["properties"]["y_millipixels"]["type"], "string");
    let condition = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_position")
        .unwrap();
    assert_eq!(
        condition["then"]["required"],
        json!(["clip", "x_millipixels", "y_millipixels"])
    );
    assert_eq!(condition["then"]["additionalProperties"], false);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("current reference expected")
    };
    assert_eq!(exchanges.load(Ordering::SeqCst), 1);
    for operation in [
        json!({"edit":"set_clip_position","clip":first.0.to_string(),"x_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":first.0.to_string(),"y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":first.0.to_string(),"x_millipixels":0,"y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":first.0.to_string(),"x_millipixels":"-0","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":first.0.to_string(),"x_millipixels":"0","y_millipixels":"0","time":"0"}),
    ] {
        let mut malformed = call(
            101,
            &edit(2, &initial.document, vec![set(first, 250_000, 0)]),
        );
        malformed["params"]["arguments"]["command"]["operations"][0] = operation;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut fixture, &replies)["error"]["code"], -32602);
        assert_eq!(
            exchanges.load(Ordering::SeqCst),
            1,
            "malformed typed arguments do not reach pipe or consume sequence2"
        );
        assert_eq!(fixture.app.root_project(), &original);
        assert_eq!(history(&fixture), initial_history);
    }
    // A well-typed domain refusal is intentionally a retained service receipt.
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(2, &initial.document, vec![set(first, 100_000_001, 0)])
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(history(&fixture), initial_history);
    let change = edit(3, &initial.document, vec![set(first, 333_333, -125_625)]);
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one position edit expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetClipPosition { clip: U64(first.0) }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let at = expected.timeline.find(first).unwrap();
    expected.timeline.tracks[at.track].clips[at.index]
        .transform
        .position
        .value = [f32::from_bits(0x43a6aaa0), f32::from_bits(0xc2fb4000)];
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "no partner/curve/timing/caption/other field write"
    );
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range,
        ),
        ui,
        "the position edit itself preserves the existing UI state"
    );
    let h = history(&fixture);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), changed);
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(4, &document, vec![set(first, 333_333, -125_625)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&fixture), h);
    fixture
        .app
        .reopen_live_edit(h.1, "Human position typing remains owned");
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(5, &document, vec![set(first, 333_333, -125_625)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit();
    assert_eq!(history(&fixture), h);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(6, &initial.document, vec![set(first, 0, 0)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let failure = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(7, &document, vec![set(first, 250_000, 0), set(group, 0, 0)]),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), h);
    let saved = fixture.path("constant-clip-position.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(8);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    // Fresh inspection remains connected and preserves unrelated opacity/sync.
    // The separate pose reader is integrated by Root, not copied into this branch.
    let before_read_history = history(&fixture);
    let mut readback = request(10);
    readback.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(readback) = exchange(&mut fixture, &send, &replies, readback)
        .result
        .unwrap()
    else {
        panic!("connected readback expected")
    };
    let row = readback
        .clips
        .iter()
        .find(|row| row.id == U64(first.0))
        .unwrap();
    assert!(matches!(
        row.opacity.as_ref(),
        Some(crate::automation::protocol::ClipOpacity::Constant { value })
            if value.as_str() == "1"
    ));
    let saved_sync = expected.timeline.clip(first).unwrap().sync_group;
    assert_eq!(
        row.sync_identity,
        Some(crate::automation::protocol::ClipSyncIdentity {
            sync_group: saved_sync
                .map_or(crate::automation::protocol::ClipSyncGroupId::None, |id| {
                    crate::automation::protocol::ClipSyncGroupId::Id(U64(id.0))
                },),
            edit_link: Some(
                expected
                    .timeline
                    .clip(first)
                    .unwrap()
                    .edit_link
                    .map_or(crate::automation::protocol::ClipSyncGroupId::None, |id| {
                        crate::automation::protocol::ClipSyncGroupId::Id(U64(id.0))
                    },)
            ),
            auto_sync_disabled: Some(expected.timeline.clip(first).unwrap().auto_sync_disabled),
        })
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), before_read_history);
    assert!(fixture.app.doc.editor.focus(vec![group]));
    let focused_history = history(&fixture);
    let mut inspect = request(11);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(current) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("focused bootstrap expected")
    };
    assert_eq!(current.document.focus, vec![U64(group.0)]);
    assert!(current.scope_locked);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(12, &current.document, vec![set(child, 0, 0)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked,
        "ancestor lock refuses equality before mutation"
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), focused_history);
    // BEGIN integrated-pose-readback: one batch, one bounded read, one Undo.
    assert!(fixture.app.doc.editor.focus(Vec::new()));
    let before_connection = fixture.app.root_project().clone();
    let connection_ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
    let before_connection_undo = fixture.app.doc.editor.undo_id();
    let mut inspect = request(13);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(current) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("fresh root reference for the unkeyed partner expected")
    };
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            14,
            &current.document,
            vec![
                Edit::SetClipPosition {
                    clip: U64(partner.0),
                    x_millipixels: I64(1250),
                    y_millipixels: I64(-2500),
                },
                Edit::SetClipScale {
                    clip: U64(partner.0),
                    scale_ppm: U64(1_500_000),
                },
                Edit::SetClipRotation {
                    clip: U64(partner.0),
                    millidegrees: I64(45_000),
                },
            ],
        ),
    )
    .result
    .unwrap()
    else {
        panic!("one connected three-channel pose batch expected")
    };
    let mut connected = before_connection.clone();
    let at = connected.timeline.find(partner).unwrap();
    let transform = &mut connected.timeline.tracks[at.track].clips[at.index].transform;
    transform.position.value = [1.25, -2.5];
    transform.scale.value = 1.5;
    transform.rotation.value = 45.0;
    assert_eq!(fixture.app.root_project(), &connected);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        connection_ui
    );
    let before_pose_read = history(&fixture);
    let mut inspect = request(15);
    inspect.document = Some(document);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(readback) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("new pose reader connected to all three actual saved writes expected")
    };
    let row = readback
        .clips
        .iter()
        .find(|row| row.id == U64(partner.0))
        .unwrap();
    assert_eq!(
        serde_json::to_value(&row.pose).unwrap(),
        json!({
            "position":{"state":"constant","value":["1.25","-2.5"]},
            "scale":{"state":"constant","value":"1.5"},
            "rotation":{"state":"constant","value":"45"}
        })
    );
    assert_eq!(fixture.app.root_project(), &connected);
    assert_eq!(history(&fixture), before_pose_read);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        connection_ui
    );
    let mut undo = request(16);
    undo.document = Some(readback.document);
    undo.command = Command::Undo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &before_connection);
    assert_eq!(fixture.app.doc.editor.undo_id(), before_connection_undo);
    // END integrated-pose-readback.
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
