//! Actual authenticated Client/MCP crop-key edits on a generated Color clip.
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
fn upsert(clip: U64, time: Time, ppm: [u64; 4]) -> Edit {
    Edit::UpsertClipCropKey {
        clip,
        time: I64(time.ticks()),
        left_ppm: U64(ppm[0]),
        top_ppm: U64(ppm[1]),
        right_ppm: U64(ppm[2]),
        bottom_ppm: U64(ppm[3]),
    }
}
fn remove(clip: U64, time: Time) -> Edit {
    Edit::RemoveClipCropKey {
        clip,
        time: I64(time.ticks()),
    }
}
fn easing(clip: U64, time: Time, easing: TransitionEasing) -> Edit {
    Edit::SetClipCropKeyEasing {
        clip,
        time: I64(time.ticks()),
        easing,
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
fn actual_mcp_crop_keys_raw_model_sample_noop_retry_rollback_one_undo_redo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.transform.crop.value = [-0.0; 4];
        clip.transform.crop.set_at(Time::ZERO, [-0.0; 4], true);
        clip.transform.crop.keyframes[0].easing = Easing::Linear;
        clip.transform
            .crop
            .set_at(clip.duration, [0.75, 0.375, 0.1875, 0.09375], true);
        clip.transform.crop.keyframes[1].easing = Easing::Hold;
        clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
        clip.transform.scale.set_at(Time(13), 1.25, true);
        clip.transform.rotation.set_at(Time(17), 12.5, true);
        clip.transform.opacity.set_at(Time(19), 0.75, true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        clip.source_in = Time(7);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
        );
        project.timeline.add_marker(Time(23), "Retained marker");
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
    let keys = initial.clips[0].crop_keys.as_ref().unwrap();
    assert_eq!(keys.key_count, U64(2));
    assert!(!keys.keys_truncated);
    assert_eq!(
        keys.keys[0]
            .value
            .each_ref()
            .map(|v| v.as_ref().unwrap().as_str()),
        ["-0"; 4]
    );
    let changes = vec![
        upsert(clip, Time::ZERO, [250000, 125000, 62500, 31250]),
        upsert(
            clip,
            Time::from_millis(1000),
            [500000, 250000, 125000, 62500],
        ),
        easing(clip, Time::from_millis(1000), TransitionEasing::EaseOut),
        remove(clip, Time::from_millis(500)),
    ];
    let change = edit(2, &initial.document, changes.clone());
    let reply = exchange(&mut f, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one crop batch")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::UpsertClipCropKey { clip },
            EditResult::UpsertClipCropKey { clip },
            EditResult::SetClipCropKeyEasing { clip },
            EditResult::RemoveClipCropKey { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let channel = &mut expected.timeline.tracks[0].clips[0].transform.crop;
    channel.set_at(Time::ZERO, [0.25, 0.125, 0.0625, 0.03125], true);
    channel.set_at(Time::from_millis(1000), [0.5, 0.25, 0.125, 0.0625], true);
    channel.keyframes[1].easing = Easing::EaseOut;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "the whole remaining project stays exact"
    );
    let channel = &f.app.root_project().timeline.tracks[0].clips[0]
        .transform
        .crop;
    assert_eq!(
        channel
            .keyframes
            .iter()
            .map(|k| k.easing)
            .collect::<Vec<_>>(),
        vec![Easing::Linear, Easing::EaseOut, Easing::Hold]
    );
    assert_eq!(
        channel.at(Time::from_millis(500)),
        [0.375, 0.1875, 0.09375, 0.046875]
    );
    assert_eq!(
        channel.at(Time::from_millis(1500)),
        [0.71875, 0.359375, 0.1796875, 0.08984375]
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change.clone()), reply);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(3, &document, changes.clone())).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            4,
            &document,
            vec![
                remove(clip, Time::ZERO),
                easing(clip, Time(1), TransitionEasing::Hold),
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
            edit(5, &initial.document, vec![remove(clip, Time::ZERO)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(6))
        .result
        .unwrap()
    else {
        panic!("raw crop keys")
    };
    let keys = read.clips[0].crop_keys.as_ref().unwrap();
    assert_eq!(keys.key_count, U64(3));
    assert_eq!(keys.keys[1].time, I64(Time::from_millis(1000).ticks()));
    assert_eq!(
        keys.keys[1]
            .value
            .each_ref()
            .map(|v| v.as_ref().unwrap().as_str()),
        ["0.5", "0.25", "0.125", "0.0625"]
    );
    assert_eq!(keys.keys[1].easing, TransitionEasing::EaseOut);
    let path = f.path("crop-keys.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(7);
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
            .crop
            .keyframes[0]
            .value
            .map(f32::to_bits),
        [(-0.0_f32).to_bits(); 4]
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change), reply);
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), h);
    let mut redo = request(8);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    // Observe unrelated legacy NaN: equal complete crop batches must keep history
    // and the editor's identity epoch, without invoking changed notification.
    f.app
        .doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN);
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(9))
        .result
        .unwrap()
    else {
        panic!("legacy reference")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(10, &read.document, changes)).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
