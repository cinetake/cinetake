//! Authenticated existing-key easing authoring with bounded readback and model samples.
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
fn easing(clip: U64, time: Time, easing: TransitionEasing) -> Edit {
    Edit::SetClipOpacityKeyEasing {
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
fn actual_mcp_opacity_key_easing_read_sample_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.transform.opacity.set_at(Time::ZERO, -0.0, true);
        clip.transform.opacity.keyframes[0].easing = Easing::Linear;
        clip.transform
            .opacity
            .set_at(Time::from_millis(2000), 1.0, true);
        clip.transform.opacity.keyframes[1].easing = Easing::Hold;
        clip.transform.rotation.set_at(Time(11), 17.0, true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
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
    let changes = vec![
        easing(clip, Time::ZERO, TransitionEasing::EaseIn),
        easing(clip, Time::from_millis(2000), TransitionEasing::EaseOut),
    ];
    let change = edit(2, &initial.document, changes.clone());
    let reply = exchange(&mut f, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one easing batch")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetClipOpacityKeyEasing { clip },
            EditResult::SetClipOpacityKeyEasing { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0]
        .transform
        .opacity
        .keyframes[0]
        .easing = Easing::EaseIn;
    expected.timeline.tracks[0].clips[0]
        .transform
        .opacity
        .keyframes[1]
        .easing = Easing::EaseOut;
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .opacity
            .at(Time::from_millis(1000)),
        0.125
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change), reply);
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
                easing(clip, Time::ZERO, TransitionEasing::Hold),
                easing(clip, Time(1), TransitionEasing::Linear),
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
            edit(
                5,
                &initial.document,
                vec![easing(clip, Time::ZERO, TransitionEasing::Hold)]
            )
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
        panic!("raw keys")
    };
    let keys = read.clips[0].opacity_keys.as_ref().unwrap();
    assert_eq!(keys.key_count, U64(2));
    assert!(!keys.keys_truncated);
    assert_eq!(keys.keys[0].easing, TransitionEasing::EaseIn);
    assert_eq!(keys.keys[1].easing, TransitionEasing::EaseOut);
    assert_eq!(keys.keys[0].value.as_ref().unwrap().as_str(), "-0");
    let path = f.path("opacity-key-easing.ctproj");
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
    let mut redo = request(8);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, redo).result.unwrap()
    else {
        panic!("Redo")
    };
    assert_eq!(f.app.root_project(), &expected);
    // The existing key branches participate unchanged in the same private batch.
    let hold = vec![
        easing(clip, Time::ZERO, TransitionEasing::Hold),
        Edit::UpsertClipOpacityKey {
            clip,
            time: I64(Time::from_millis(2000).ticks()),
            opacity_ppm: U64(1000000),
        },
        Edit::RemoveClipOpacityKey { clip, time: I64(1) },
    ];
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, edit(9, &document, hold))
        .result
        .unwrap()
    else {
        panic!("mixed key branches")
    };
    expected.timeline.tracks[0].clips[0]
        .transform
        .opacity
        .keyframes[0]
        .easing = Easing::Hold;
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .opacity
            .at(Time::from_millis(1000)),
        0.0
    );
    let Outcome::Edited { changed: true, .. } = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            10,
            &document,
            vec![easing(clip, Time::ZERO, TransitionEasing::Linear)],
        ),
    )
    .result
    .unwrap() else {
        panic!("Linear")
    };
    expected.timeline.tracks[0].clips[0]
        .transform
        .opacity
        .keyframes[0]
        .easing = Easing::Linear;
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .opacity
            .at(Time::from_millis(1000)),
        0.5
    );
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .opacity
            .keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    // Raw unrelated legacy observation, not an ordinary user edit. Equal easing
    // must keep history without snapshot PartialEq reacting to NaN.
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(11))
        .result
        .unwrap()
    else {
        panic!("legacy reference")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                12,
                &read.document,
                vec![easing(clip, Time::ZERO, TransitionEasing::Linear)]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
