//! Actual existing MCP tool -> authenticated pipe -> UI-thread track metadata edit.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, TrackHeight};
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
fn set(track: U64, height: TrackHeight) -> Edit {
    Edit::SetTrackHeight { track, height }
}
fn page(sequence: u64, document: &DocumentRef) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::InspectTracks {
        offset: U64(0),
        limit: 1,
    };
    request
}
fn history(fixture: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    )
}
fn changed(reply: &Reply) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("changed height expected")
    };
    document.clone()
}

#[test]
fn actual_mcp_track_height_read_retry_reset_noop_rollback_undo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let target = U64(9_007_199_254_740_993);
    let locked = U64(77);
    fixture.app.doc.editor.apply_untracked(|project| {
        let row = &mut project.timeline.tracks[0];
        row.id = TrackId(target.0);
        row.name = Some("Retained display metadata fixture".into());
        row.volume = 0.75;
        row.muted = true;
        row.hidden = true;
        row.camera_exempt = true;
        row.ducking = Some(ct_model::audio::Ducking::default());
        assert!(row.height.is_none());
        let mut other = Track::new(TrackId(locked.0));
        other.locked = true;
        project.timeline.tracks.push(other);
    });
    fixture.app.set_selection(vec![fixture.clip]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time(1), Time::from_millis(700)));
    let original = fixture.app.root_project().clone();
    let settings = fixture.app.settings.clone();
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
        panic!("current document")
    };
    let Outcome::TracksInfo { inspection } =
        exchange(&mut fixture, &send, &replies, page(2, &initial.document))
            .result
            .unwrap()
    else {
        panic!("raw height page")
    };
    assert_eq!(inspection.tracks[0].id, target);
    assert_eq!(inspection.tracks[0].height, Some(TrackHeight::None));
    let change = edit(
        3,
        &initial.document,
        vec![set(target, TrackHeight::Value(U64(96)))],
    );
    let reply = exchange(&mut fixture, &send, &replies, change.clone());
    let document = changed(&reply);
    assert!(
        matches!(reply.result.as_ref().unwrap(), Outcome::Edited { operations, .. }
        if operations == &vec![EditResult::SetTrackHeight { track: target }])
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].height = Some(96);
    assert_eq!(fixture.app.root_project(), &expected);
    let h = history(&fixture);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, change.clone()),
        reply
    );
    let Outcome::TracksInfo { inspection } =
        exchange(&mut fixture, &send, &replies, page(4, &document))
            .result
            .unwrap()
    else {
        panic!("height96 page")
    };
    assert_eq!(
        inspection.tracks[0].height,
        Some(TrackHeight::Value(U64(96)))
    );
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(5, &document, vec![set(target, TrackHeight::Value(U64(96)))])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&fixture), h);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                6,
                &initial.document,
                vec![set(target, TrackHeight::Value(U64(120)))]
            )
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
        edit(
            7,
            &document,
            vec![
                set(target, TrackHeight::Value(U64(120))),
                set(locked, TrackHeight::None),
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), h);
    let reset = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(8, &document, vec![set(target, TrackHeight::Value(U64(58)))]),
    );
    let document = changed(&reset);
    assert_eq!(fixture.app.root_project(), &original);
    let reset_history = history(&fixture);
    let Outcome::TracksInfo { inspection } =
        exchange(&mut fixture, &send, &replies, page(9, &document))
            .result
            .unwrap()
    else {
        panic!("default height page")
    };
    assert_eq!(inspection.tracks[0].height, Some(TrackHeight::None));
    assert!(matches!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(10, &document, vec![set(target, TrackHeight::None)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(exchange(&mut fixture, &send, &replies, change), reply);
    assert_eq!(
        fixture.app.root_project(),
        &original,
        "older retry must not revive96"
    );
    assert_eq!(history(&fixture), reset_history);
    let mut undo = request(11);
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
        panic!("one reset Undo")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    let mut redo = request(12);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, redo)
        .result
        .unwrap()
    else {
        panic!("one reset Redo")
    };
    assert_eq!(fixture.app.root_project(), &original);
    changed(&exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            13,
            &document,
            vec![set(target, TrackHeight::Value(U64(96)))],
        ),
    ));
    assert_eq!(fixture.app.root_project(), &expected);
    let path = fixture.path("track-height.ctproj");
    fixture.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(fixture.app.settings, settings);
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
