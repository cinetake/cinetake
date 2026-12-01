//! Real authenticated Client/MCP key authoring, model samples and history/persistence.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64, TransitionEasing};
use ct_model::animation::Easing;
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(f, replies))
}
fn inspect(sequence: u64) -> Request {
    let mut request = request(sequence);
    request.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    request
}
fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
}
fn upsert(clip: U64, time: Time, millidegrees: i64) -> Edit {
    Edit::UpsertClipRotationKey {
        clip,
        time: I64(time.ticks()),
        millidegrees: I64(millidegrees),
    }
}
fn remove(clip: U64, time: Time) -> Edit {
    Edit::RemoveClipRotationKey {
        clip,
        time: I64(time.ticks()),
    }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
#[test]
fn actual_mcp_rotation_keys_read_sample_retry_noop_rollback_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.transform.rotation.set_at(Time::ZERO, -0.0, true);
        clip.transform.rotation.keyframes[0].easing = Easing::Linear;
        clip.transform
            .rotation
            .set_at(Time::from_millis(2000), 90.0, true);
        clip.transform.rotation.keyframes[1].easing = Easing::Hold;
        clip.transform.rotation.set_at(Time(37), 7200.0, true);
        clip.transform
            .position
            .set_at(Time(11), [17.0, -23.0], true);
        clip.transform.scale.set_at(Time(13), 0.75, true);
        clip.transform.opacity.set_at(Time(17), 0.25, true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
    });
    let clip = U64(f.clip.0);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(125) + Time(7);
    f.app.state.timeline.range = Some((Time(1), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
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
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("bootstrap")
    };
    let raw = initial.clips[0].rotation_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(3));
    assert_eq!(raw.keys[0].value.as_ref().unwrap().as_str(), "-0");
    assert!(!raw.keys_truncated);
    let changes = vec![
        upsert(clip, Time::ZERO, -45000),
        upsert(clip, Time::from_millis(1000), 45000),
        remove(clip, Time(37)),
        Edit::SetClipRotationKeyEasing {
            clip,
            time: I64(Time::from_millis(2000).ticks()),
            easing: TransitionEasing::EaseOut,
        },
    ];
    let change_request = edit(2, &initial.document, changes.clone());
    let reply = exchange(&mut f, &send, &replies, change_request.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one key batch")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::UpsertClipRotationKey { clip },
            EditResult::UpsertClipRotationKey { clip },
            EditResult::RemoveClipRotationKey { clip },
            EditResult::SetClipRotationKeyEasing { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let channel = &mut expected.timeline.tracks[0].clips[0].transform.rotation;
    channel.set_at(Time::ZERO, -45.0, true);
    channel.set_at(Time::from_millis(1000), 45.0, true);
    assert!(channel.remove_keyframe(Time(37)));
    channel.keyframes[2].easing = Easing::EaseOut;
    assert_eq!(f.app.root_project(), &expected);
    let channel = &f.app.root_project().timeline.tracks[0].clips[0]
        .transform
        .rotation;
    assert_eq!(channel.keyframes[0].easing, Easing::Linear);
    assert_eq!(channel.keyframes[1].easing, Easing::EaseInOut);
    assert_eq!(channel.keyframes[2].easing, Easing::EaseOut);
    // Literal linear negative-to-positive midpoint and ordinary eased midpoint.
    assert_eq!(channel.at(Time::from_millis(500)), 0.0);
    assert_eq!(channel.at(Time::from_millis(1500)), 67.5);
    let h = history(&f);
    let owner = f.app.doc.editor.owner();
    assert_eq!(exchange(&mut f, &send, &replies, change_request), reply);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(3, &document, changes.clone())).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(4, &document, vec![remove(clip, Time::from_millis(500))])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            5,
            &document,
            vec![
                remove(clip, Time::from_millis(1000)),
                upsert(U64(u64::MAX), Time::ZERO, 0),
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(6, &initial.document, vec![remove(clip, Time::ZERO)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(7))
        .result
        .unwrap()
    else {
        panic!("read keys")
    };
    let raw = read.clips[0].rotation_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(3));
    assert_eq!(raw.keys[1].time, I64(Time::from_millis(1000).ticks()));
    assert_eq!(raw.keys[1].value.as_ref().unwrap().as_str(), "45");
    assert_eq!(raw.keys[1].easing, TransitionEasing::EaseInOut);
    assert_eq!(raw.keys[2].easing, TransitionEasing::EaseOut);
    let path = f.path("rotation-keys.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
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
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .rotation
            .keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    // Explicit raw legacy observation, not an ordinary user edit. Pure no-ops
    // must not create a NaN-induced history entry or revoke asynchronous custody.
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(10))
        .result
        .unwrap()
    else {
        panic!("fresh legacy observation")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let owner = f.app.doc.editor.owner();
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(11, &read.document, changes)).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                12,
                &read.document,
                vec![remove(clip, Time::from_millis(500))]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    // Busy still precedes equal values and must leave the human edit open.
    f.app
        .reopen_live_edit(h.1, "Human rotation typing remains owned");
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(13, &read.document, vec![upsert(clip, Time::ZERO, -45000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(history(&f), h);
    f.app.finish_live_edit();
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
