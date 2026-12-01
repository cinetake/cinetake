//! Authenticated chosen-corner keys, with one owner and canonical linked selection.
use super::*;
use crate::automation::protocol::{
    ClipCornerPin, DocumentRef, Edit, EditResult, I64, Inspection, TransitionEasing,
};
use ct_model::{
    Clip, ClipSource, Easing, Group, Timeline,
    motion::{CornerPin, MotionPath},
};

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("corner metadata")
    };
    page
}
fn upsert(clip: U64, corner: u64, time: Time, [x, y]: [i64; 2]) -> Edit {
    Edit::UpsertClipCornerKey {
        clip,
        corner_index: U64(corner),
        time: I64(time.ticks()),
        x_ppm: I64(x),
        y_ppm: I64(y),
    }
}
fn remove(clip: U64, corner: u64, time: Time) -> Edit {
    Edit::RemoveClipCornerKey {
        clip,
        corner_index: U64(corner),
        time: I64(time.ticks()),
    }
}
fn easing(clip: U64, corner: u64, time: Time, easing: TransitionEasing) -> Edit {
    Edit::SetClipCornerKeyEasing {
        clip,
        corner_index: U64(corner),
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
fn ui(f: &Fixture) -> (Vec<ct_model::ClipId>, Time, Time, Option<(Time, Time)>) {
    (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    )
}

#[test]
fn actual_mcp_corner_keys_sample_noop_rollback_retry_one_undo_reopen_and_focused_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let mut partner = None;
    let mut group = None;
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        let mut pin = CornerPin::default();
        pin.points[0].value = [-0.0, 0.125];
        pin.points[0].set_at(Time::ZERO, [-0.0, 0.0], true);
        pin.points[0].keyframes[0].easing = Easing::Linear;
        pin.points[0].set_at(clip.duration, [1.0, 0.5], true);
        pin.points[0].keyframes[1].easing = Easing::Hold;
        pin.points[2].set_at(Time(37), [1.125, 0.875], true);
        pin.points[2].keyframes[0].easing = Easing::EaseOut;
        clip.transform.corner_pin = Some(pin);
        clip.source_in = Time(7);
        clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
        clip.transform.scale.set_at(Time(13), 1.25, true);
        clip.transform.rotation.set_at(Time(19), 12.5, true);
        clip.transform.opacity.set_at(Time(23), 0.75, true);
        clip.transform.crop.set_at(Time(29), [0.125; 4], true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        clip.transform.motion_path = Some(MotionPath::new(
            vec![[-3.0, 4.0], [9.0, 12.0]],
            clip.duration,
        ));
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
        );
        project.timeline.add_marker(Time(41), "Retained marker");
        project.timeline.add_track(1);
        let other = project
            .timeline
            .insert_clip(1, project.timeline.tracks[0].clips[0].clone())
            .unwrap();
        project.timeline.link_clips(&[first, other]).unwrap();
        partner = Some(other);
        let child = project.timeline.clone();
        let duration = child.end();
        project.timeline = Timeline::with_tracks(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        duration,
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(duration),
                    ),
                )
                .unwrap(),
        );
    });
    let group = group.unwrap();
    crate::ui::groups::open(&mut f.app, group);
    // Both linked IDs are selected before the first remote history snapshot.
    f.app.set_selection(vec![first, partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let saved_ui = ui(&f);
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let clip = U64(first.0);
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
                |req| client.exchange(req),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    let ClipCornerPin::Custom { corners } = initial.clips[0].corner_pin.as_ref().unwrap() else {
        panic!("existing custom pin")
    };
    assert_eq!(corners[0].key_count, U64(2));
    assert_eq!(corners[0].base_value[0].as_ref().unwrap().as_str(), "-0");
    let operations = vec![
        upsert(clip, 0, Time::ZERO, [250000, 125000]),
        upsert(clip, 0, Time::from_millis(1000), [500000, 250000]),
        easing(clip, 0, Time::from_millis(1000), TransitionEasing::EaseOut),
        upsert(clip, 1, Time::from_millis(2000), [1500000, 250000]),
        remove(clip, 2, Time(7)),
    ];
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: operations.clone(),
        },
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations: results,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one corner-key batch")
    };
    assert_eq!(
        results,
        &vec![
            EditResult::UpsertClipCornerKey { clip },
            EditResult::UpsertClipCornerKey { clip },
            EditResult::SetClipCornerKeyEasing { clip },
            EditResult::UpsertClipCornerKey { clip },
            EditResult::RemoveClipCornerKey { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let child = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = child.find(first).unwrap();
    let pin = child.tracks[at.track].clips[at.index]
        .transform
        .corner_pin
        .as_mut()
        .unwrap();
    pin.points[0].set_at(Time::ZERO, [0.25, 0.125], true);
    pin.points[0].set_at(Time::from_millis(1000), [0.5, 0.25], true);
    pin.points[0].keyframes[1].easing = Easing::EaseOut;
    pin.points[1].set_at(Time::from_millis(2000), [1.5, 0.25], true);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "other points, linked partner, source clocks and whole other content stay exact"
    );
    let pin = f
        .app
        .project()
        .timeline
        .clip(first)
        .unwrap()
        .transform
        .corner_pin
        .as_ref()
        .unwrap();
    assert_eq!(
        pin.points[0]
            .keyframes
            .iter()
            .map(|k| k.easing)
            .collect::<Vec<_>>(),
        vec![Easing::Linear, Easing::EaseOut, Easing::Hold]
    );
    assert_eq!(pin.points[0].at(Time::from_millis(500)), [0.375, 0.1875]);
    assert_eq!(pin.points[0].at(Time::from_millis(1500)), [0.9375, 0.46875]);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: operations.clone(),
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                remove(clip, 0, Time::from_millis(1000)),
                easing(clip, 0, Time(1), TransitionEasing::Hold),
            ],
        },
    );
    let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![remove(clip, 0, Time::ZERO)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let ClipCornerPin::Custom { corners } = read.clips[0].corner_pin.as_ref().unwrap() else {
        panic!("same existing summary")
    };
    assert_eq!(corners[0].key_count, U64(3));
    assert_eq!(corners[1].key_count, U64(1));
    assert_eq!(corners[2].key_count, U64(1));
    assert_eq!(
        (corners[0].first_key_time, corners[0].last_key_time),
        (Some(I64(0)), Some(I64(Time::from_millis(2000).ticks())))
    );
    let path = f.path("corner-keys.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(ui(&f), saved_ui, "canonical linked selection before Undo");
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(ui(&f), saved_ui);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(ui(&f), saved_ui);
    assert_eq!(f.app.settings, settings);
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human corner gesture");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: operations.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.finish_live_edit();
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: operations.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
    // Other pin points and unrelated fields may retain legacy NaN. Chosen-curve
    // admission and complete bitwise slot equality still keep true no-ops inert.
    f.app.doc.editor.apply_untracked(|p| {
        let clip = p.timeline.clip(first).unwrap().id;
        let at = p.timeline.find(clip).unwrap();
        let saved = &mut p.timeline.tracks[at.track].clips[at.index];
        saved.audio.volume.value = f32::NAN;
        saved.transform.corner_pin.as_mut().unwrap().points[3].value[0] =
            f32::from_bits(0x7fc00023);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: operations.clone(),
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    f.app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = true;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: operations.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = false;
        let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch { operations },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
