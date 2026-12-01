//! Actual MCP -> authenticated pipe -> UI-thread saved camera-follow edit.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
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
fn set(track: U64, camera_exempt: bool) -> Edit {
    Edit::SetTrackCameraExempt {
        track,
        camera_exempt,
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
fn actual_mcp_track_camera_set_retry_noop_busy_stale_rollback_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let target = U64(9_007_199_254_740_993);
    let locked = U64(77);
    fixture.app.doc.editor.apply_untracked(|project| {
        let track = &mut project.timeline.tracks[0];
        track.id = TrackId(target.0);
        track.name = Some("Camera-follow fixture".into());
        track.height = Some(96);
        track.volume = 0.75;
        track.muted = true;
        track.hidden = true;
        track.ducking = Some(ct_model::audio::Ducking::default());
        assert!(!track.camera_exempt);
        let mut other = Track::new(TrackId(locked.0));
        other.locked = true;
        project.timeline.tracks.push(other);
        let id = project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900) + Time(7),
            "Retained manual caption".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    });
    fixture.app.set_selection(vec![fixture.clip]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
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
            .contains(&json!("set_track_camera_exempt"))
    );
    assert_eq!(schema["properties"]["camera_exempt"]["type"], "boolean");
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_track_camera_exempt")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["track", "camera_exempt"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(
        rule["then"]["properties"]["camera_exempt"]["type"],
        "boolean"
    );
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
        panic!("current reference expected")
    };
    assert_eq!(initial.clips[0].track, target);
    let change = edit(2, &initial.document, vec![set(target, true)]);
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("saved camera flag edit expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetTrackCameraExempt { track: target }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.tracks[0].camera_exempt = true;
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "only the saved camera boolean changes"
    );
    let h = history(&fixture);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), changed);
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(3, &document, vec![set(target, true)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&fixture), h);
    fixture
        .app
        // Keep the completed camera edit: None deliberately reopens ALL prior
        // Undo steps, whereas this fixture needs a new unchanged human gesture.
        .reopen_live_edit(h.1, "Human camera typing remains owned");
    assert_eq!(history(&fixture), h);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(4, &document, vec![set(target, true)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(
        fixture.app.has_open_live_edit(),
        "service must not finish human typing even for equality"
    );
    fixture.app.finish_live_edit();
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(5, &initial.document, vec![set(target, false)])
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
        edit(6, &document, vec![set(locked, false)]),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(0)));
    let failure = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(7, &document, vec![set(target, false), set(locked, true)]),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), h);
    let saved = fixture.path("track-camera.ctproj");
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
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
