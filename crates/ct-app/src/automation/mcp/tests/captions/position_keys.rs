//! Real authenticated Client/MCP key authoring, model samples and history/persistence.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64, TransitionEasing};
use ct_model::{Clip, ClipSource, Group, Timeline, animation::Easing};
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
fn upsert(clip: U64, time: Time, x: i64, y: i64) -> Edit {
    Edit::UpsertClipPositionKey {
        clip,
        time: I64(time.ticks()),
        x_millipixels: I64(x),
        y_millipixels: I64(y),
    }
}
fn remove(clip: U64, time: Time) -> Edit {
    Edit::RemoveClipPositionKey {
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
fn actual_mcp_position_keys_read_sample_retry_noop_rollback_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let mut group_id = None;
    let mut child_id = None;
    let mut partner_id = None;
    let first = f.clip;
    f.app.doc.editor.apply_untracked(|project| {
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
        let partner = project.timeline.insert_clip(1, picture()).unwrap();
        partner_id = Some(partner);
        project.timeline.link_clips(&[first, partner]).unwrap();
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
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.transform
            .position
            .set_at(Time::ZERO, [-0.0, 0.0], true);
        clip.transform.position.keyframes[0].easing = Easing::Linear;
        clip.transform
            .position
            .set_at(Time::from_millis(2000), [100.0, -200.0], true);
        clip.transform.position.keyframes[1].easing = Easing::Hold;
        clip.transform.position.set_at(Time(17), [7.0, 9.0], true);
        clip.transform.rotation.set_at(Time(17), 12.5, true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
    });
    let group = group_id.unwrap();
    let child = child_id.unwrap();
    let clip = U64(f.clip.0);
    // Ordinary history synchronizes linked selections; start in that canonical state.
    f.app.set_selection(vec![f.clip, partner_id.unwrap()]);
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
    let raw = initial.clips[0].position_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(3));
    assert_eq!(raw.keys[0].value[0].as_ref().unwrap().as_str(), "-0");
    assert!(!raw.keys_truncated);
    let changes = vec![
        upsert(clip, Time::ZERO, 25000, -50000),
        upsert(clip, Time::from_millis(1000), 50000, -100000),
        Edit::SetClipPositionKeyEasing {
            clip,
            time: I64(Time::from_millis(2000).ticks()),
            easing: TransitionEasing::EaseOut,
        },
        remove(clip, Time(17)),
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
            EditResult::UpsertClipPositionKey { clip },
            EditResult::UpsertClipPositionKey { clip },
            EditResult::SetClipPositionKeyEasing { clip },
            EditResult::RemoveClipPositionKey { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let channel = &mut expected.timeline.tracks[0].clips[0].transform.position;
    channel.set_at(Time::ZERO, [25.0, -50.0], true);
    channel.set_at(Time::from_millis(1000), [50.0, -100.0], true);
    channel.remove_keyframe(Time(17));
    channel.keyframes[2].easing = Easing::EaseOut;
    assert_eq!(f.app.root_project(), &expected);
    let channel = &f.app.root_project().timeline.tracks[0].clips[0]
        .transform
        .position;
    assert_eq!(channel.keyframes[0].easing, Easing::Linear);
    assert_eq!(channel.keyframes[1].easing, Easing::EaseInOut);
    assert_eq!(channel.keyframes[2].easing, Easing::EaseOut);
    // Literal linear and default-eased midpoint samples on both axes.
    assert_eq!(channel.at(Time::from_millis(500)), [37.5, -75.0]);
    assert_eq!(channel.at(Time::from_millis(1500)), [75.0, -150.0]);
    let h = history(&f);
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
    f.app
        .reopen_live_edit(h.1, "Human position-key edit remains owned");
    assert_eq!(
        exchange(&mut f, &send, &replies, edit(5, &document, changes.clone()))
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    assert_eq!(history(&f), h);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            6,
            &document,
            vec![
                remove(clip, Time::from_millis(1000)),
                Edit::RenameClip {
                    clip,
                    name: Some("Rollback literal".into()),
                },
                Edit::SetClipPositionKeyEasing {
                    clip,
                    time: I64(1),
                    easing: TransitionEasing::Hold,
                },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(2)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(7, &initial.document, vec![remove(clip, Time::ZERO)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(8))
        .result
        .unwrap()
    else {
        panic!("read keys")
    };
    let raw = read.clips[0].position_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(3));
    assert_eq!(raw.keys[1].time, I64(Time::from_millis(1000).ticks()));
    assert_eq!(raw.keys[1].value[0].as_ref().unwrap().as_str(), "50");
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui,
        "key edits, reads, no-ops and rollback preserve the current UI before history"
    );
    let path = f.path("position-keys.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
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
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .position
            .keyframes[0]
            .value[0]
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let mut redo = request(10);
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
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(11))
        .result
        .unwrap()
    else {
        panic!("fresh legacy observation")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let mut net_equal = changes;
    net_equal.extend([
        upsert(clip, Time::ZERO, 26000, -52000),
        upsert(clip, Time::ZERO, 25000, -50000),
    ]);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(12, &read.document, net_equal)).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                13,
                &read.document,
                vec![remove(clip, Time::from_millis(500))]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    // Focus and ancestor admission precede even equal/missing-key no-ops.
    assert!(f.app.doc.editor.focus(vec![group]));
    let h = history(&f);
    let Outcome::Inspection(locked) = exchange(&mut f, &send, &replies, inspect(14))
        .result
        .unwrap()
    else {
        panic!("locked focus observation")
    };
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(15, &locked.document, vec![remove(U64(child.0), Time(1))])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    assert!(f.app.doc.editor.focus(Vec::new()));
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[2].locked = false;
        let wrapper = &mut project.timeline.tracks[2].clips[0];
        wrapper.duration += Time(1);
        wrapper.source_len = Some(wrapper.duration);
    });
    assert!(f.app.doc.editor.focus(vec![group]));
    let Outcome::Inspection(stale_wrapper) = exchange(&mut f, &send, &replies, inspect(16))
        .result
        .unwrap()
    else {
        panic!("raw non-fixed-point focus")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                17,
                &stale_wrapper.document,
                vec![remove(U64(child.0), Time(1))]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
