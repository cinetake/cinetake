//! Authenticated MCP/pipe -> UI transaction, using generated valid picture clips.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::{Clip, ClipSource};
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
fn scale(clip: ct_model::ClipId, ppm: u64) -> Edit {
    Edit::SetClipScale {
        clip: U64(clip.0),
        scale_ppm: U64(ppm),
    }
}
fn rotate(clip: ct_model::ClipId, millidegrees: i64) -> Edit {
    Edit::SetClipRotation {
        clip: U64(clip.0),
        millidegrees: I64(millidegrees),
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
fn actual_mcp_scalar_pose_strict_bounds_keys_atomic_retry_noop_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let clip = fixture.clip;
    let mut keyed = None;
    // Generated raw fixture setup precedes the reference bootstrap; it is not a
    // claim that an unchecked observation was an ordinary user edit.
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        let mut second = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([70, 50, 30, 255]),
            Time::ZERO,
            None,
        );
        second.transform.rotation.set_at(Time::ZERO, 0.0, true);
        keyed = Some(project.timeline.insert_clip(1, second).unwrap());
        let at = project.timeline.find(clip).unwrap();
        let current = &mut project.timeline.tracks[at.track].clips[at.index];
        current.transform.rotation.value = -0.0;
        current
            .transform
            .position
            .set_at(Time::from_millis(77), [4.0, 8.0], true);
        current
            .audio
            .volume
            .set_at(Time::from_millis(101), 0.75, true);
        current.name = Some("Retained scalar picture".into());
        project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900) + Time(7),
            "Unchanged caption".into(),
        );
    });
    let keyed = keyed.unwrap();
    fixture.app.set_selection(vec![clip]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let original = fixture.app.root_project().clone();
    let original_history = history(&fixture);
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
    for (tag, member) in [
        ("set_clip_scale", "scale_ppm"),
        ("set_clip_rotation", "millidegrees"),
    ] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(tag))
        );
        assert_eq!(schema["properties"][member]["type"], "string");
        let condition = schema["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
            .unwrap();
        assert_eq!(
            condition["then"]["required"],
            json!(["edit", "clip", member])
        );
        assert_eq!(condition["then"]["additionalProperties"], false);
    }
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
        panic!("fresh reference expected")
    };
    assert_eq!(exchanges.load(Ordering::SeqCst), 1);
    for operation in [
        json!({"edit":"set_clip_scale","clip":clip.0.to_string()}),
        json!({"edit":"set_clip_scale","clip":clip.0.to_string(),"scale_ppm":1500000}),
        json!({"edit":"set_clip_rotation","clip":clip.0.to_string(),"millidegrees":"-0"}),
        json!({"edit":"set_clip_rotation","clip":clip.0.to_string(),"millidegrees":"0","scale_ppm":"1000000"}),
    ] {
        let mut malformed = call(101, &edit(2, &initial.document, vec![rotate(clip, 0)]));
        malformed["params"]["arguments"]["command"]["operations"][0] = operation;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut fixture, &replies)["error"]["code"], -32602);
        assert_eq!(
            exchanges.load(Ordering::SeqCst),
            1,
            "malformed arguments never reach service or consume sequence2"
        );
        assert_eq!(fixture.app.root_project(), &original);
        assert_eq!(history(&fixture), original_history);
    }
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(2, &initial.document, vec![rotate(clip, 0)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(
        fixture
            .app
            .root_project()
            .timeline
            .clip(clip)
            .unwrap()
            .transform
            .rotation
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(history(&fixture), original_history);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(3, &initial.document, vec![scale(clip, u64::MAX)])
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(history(&fixture), original_history);
    let change = edit(
        4,
        &initial.document,
        vec![scale(clip, 1_500_000), rotate(clip, -12_500)],
    );
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one mixed scalar transaction expected")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetClipScale { clip: U64(clip.0) },
            EditResult::SetClipRotation { clip: U64(clip.0) }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let at = expected.timeline.find(clip).unwrap();
    expected.timeline.tracks[at.track].clips[at.index]
        .transform
        .scale
        .value = 1.5;
    expected.timeline.tracks[at.track].clips[at.index]
        .transform
        .rotation
        .value = -12.5;
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "only both addressed scalar values changed"
    );
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    let changed_history = history(&fixture);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, change),
        changed,
        "exact receipt retry"
    );
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                5,
                &document,
                vec![scale(clip, 1_500_000), rotate(clip, -12_500)]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&fixture), changed_history);
    fixture
        .app
        .reopen_live_edit(changed_history.1, "Unrelated human typing stays owned");
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(6, &document, vec![scale(clip, 1_500_000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit();
    assert_eq!(history(&fixture), changed_history);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(7, &initial.document, vec![rotate(clip, 90_000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let failed = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(8, &document, vec![scale(clip, 2_000_000), rotate(keyed, 0)]),
    )
    .result
    .unwrap_err();
    assert_eq!(
        (failed.code, failed.operation),
        (Code::InvalidEdit, Some(1)),
        "even an equal authored key rolls back the preceding scalar write"
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), changed_history);
    let saved = fixture.path("constant-picture-scale-rotation.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(9);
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
    assert_eq!(
        fixture
            .app
            .root_project()
            .timeline
            .clip(clip)
            .unwrap()
            .transform
            .rotation
            .value
            .to_bits(),
        (-0.0_f32).to_bits(),
        "Undo restores the saved signed zero, not a normalized value"
    );
    assert!(
        !fixture.app.doc.editor.can_undo(),
        "the mixed batch added one history item"
    );
    let mut redo = request(10);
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
    let before_read = history(&fixture);
    let mut inspect = request(11);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(readback) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("connected reader expected")
    };
    assert!(readback.clips.iter().any(|row| row.id == U64(clip.0)));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), before_read);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
