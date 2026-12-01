//! Authenticated Add/Remove and exact stored rows on generated Color content.
use super::*;
use crate::automation::protocol::{
    ClipBehaviorKind, ClipBehaviorPhase, DocumentRef, Edit, EditResult,
};
use ct_model::{
    animation::Easing,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
};

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(f, replies))
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn add(clip: U64, kind: ClipBehaviorKind, phase: ClipBehaviorPhase) -> Edit {
    Edit::AddClipBehavior {
        clip,
        behavior_kind: kind,
        behavior_phase: phase,
    }
}
fn remove(clip: U64, index: u64) -> Edit {
    Edit::RemoveClipBehavior {
        clip,
        index: U64(index),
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
fn actual_mcp_behavior_presets_read_add_remove_model_rollback_retry_one_undo_redo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|p| {
        let clip = &mut p.timeline.tracks[0].clips[0];
        let mut row = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
        row.amount = -0.0;
        row.cycles = 7.25;
        row.progress.value = 0.75;
        row.progress.set_at(Time(17), 0.125, true);
        row.progress.keyframes[0].easing = Easing::Hold;
        clip.transform.behaviors = vec![row.clone(), row];
        clip.transform.behaviors[1].amount = 0.375;
        clip.source_in = Time(7);
        clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
        clip.transform.scale.set_at(Time(13), 1.25, true);
        clip.transform.rotation.set_at(Time(19), 12.5, true);
        clip.transform.opacity.set_at(Time(23), 0.75, true);
        clip.transform.crop.value = [-0.0, 0.125, 0.25, 0.375];
        clip.audio.volume.set_at(Time(31), 0.25, true);
        p.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
        );
        p.timeline.add_marker(Time(29), "Retained marker");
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
    let req = next(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, req).result.unwrap()
    else {
        panic!("bootstrap")
    };
    let raw = initial.clips[0].behaviors.as_ref().unwrap();
    assert_eq!(
        (
            raw.behavior_count,
            raw.behaviors.len(),
            raw.behaviors_truncated
        ),
        (U64(2), 2, false)
    );
    assert_eq!(raw.behaviors[0].amount.as_ref().unwrap().as_str(), "-0");
    assert_eq!(raw.behaviors[1].amount.as_ref().unwrap().as_str(), "0.375");
    let changes = vec![
        add(clip, ClipBehaviorKind::Pop, ClipBehaviorPhase::During),
        add(clip, ClipBehaviorKind::Slide, ClipBehaviorPhase::Exit),
        remove(clip, 0),
    ];
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: changes,
        },
    );
    let reply = exchange(&mut f, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one behavior batch")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::AddClipBehavior {
                clip,
                index: U64(2)
            },
            EditResult::AddClipBehavior {
                clip,
                index: U64(3)
            },
            EditResult::RemoveClipBehavior {
                clip,
                index: U64(0)
            }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let target = &mut expected.timeline.tracks[0].clips[0];
    target.transform.behaviors.push(Behavior::new(
        BehaviorKind::Pop,
        BehaviorPhase::During,
        target.duration,
    ));
    target.transform.behaviors.push(Behavior::new(
        BehaviorKind::Slide,
        BehaviorPhase::Exit,
        target.duration,
    ));
    target.transform.behaviors.remove(0);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only exact requested behavior rows differ"
    );
    let rows = &f.app.root_project().timeline.tracks[0].clips[0]
        .transform
        .behaviors;
    assert_eq!(
        rows[0], original.timeline.tracks[0].clips[0].transform.behaviors[1],
        "second duplicate retains custom progress/parameters"
    );
    assert_eq!((rows[1].amount, rows[1].cycles), (0.2, 3.0));
    assert_eq!((rows[2].amount, rows[2].cycles), (160.0, 3.0));
    assert_eq!(
        rows[2]
            .progress
            .keyframes
            .iter()
            .map(|k| (k.time, k.value, k.easing))
            .collect::<Vec<_>>(),
        vec![
            (Time::from_millis(1400), 0.0, Easing::Linear),
            (Time::from_millis(2000), 1.0, Easing::Linear)
        ]
    );
    assert_eq!(rows[2].sample(Time::from_millis(1700)).offset, [-80.0, 0.0]);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change.clone()), reply);
    assert_eq!(history(&f), h);
    let noop = || {
        vec![
            add(clip, ClipBehaviorKind::Shake, ClipBehaviorPhase::Entry),
            remove(clip, 3),
        ]
    };
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch { operations: noop() },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                add(clip, ClipBehaviorKind::Pulse, ClipBehaviorPhase::During),
                remove(clip, 99),
            ],
        },
    );
    let error = exchange(&mut f, &send, &replies, req).result.unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &expected);
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![remove(clip, 0)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let req = next(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, req).result.unwrap() else {
        panic!("raw presets")
    };
    let raw = read.clips[0].behaviors.as_ref().unwrap();
    assert_eq!(raw.behavior_count, U64(3));
    assert_eq!(
        (
            raw.behaviors[1].index,
            raw.behaviors[1].kind,
            raw.behaviors[1].phase
        ),
        (U64(1), ClipBehaviorKind::Pop, ClipBehaviorPhase::During)
    );
    assert_eq!(
        (
            raw.behaviors[2].progress.first_key,
            raw.behaviors[2].progress.last_key
        ),
        (
            Some(crate::automation::protocol::I64(
                Time::from_millis(1400).ticks()
            )),
            Some(crate::automation::protocol::I64(
                Time::from_millis(2000).ticks()
            ))
        )
    );
    let path = f.path("behavior-presets.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, req).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, req).result,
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
    f.app
        .doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN);
    let req = next(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, req).result.unwrap() else {
        panic!("legacy reference")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch { operations: noop() },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    // A fresh authenticated request can remove an explicitly observed invalid
    // old row without adopting numeric policy or touching the surrounding curve.
    f.app.doc.editor.apply_untracked(|p| {
        let row = &mut p.timeline.tracks[0].clips[0].transform.behaviors[1];
        row.amount = f32::from_bits(0x7fc00029);
        row.cycles = f32::INFINITY;
        row.progress.value = f32::NAN;
        row.progress.keyframes.reverse();
    });
    let req = next(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, req).result.unwrap() else {
        panic!("invalid raw row")
    };
    let raw = &read.clips[0].behaviors.as_ref().unwrap().behaviors[1];
    assert!(raw.amount.is_none() && raw.cycles.is_none() && raw.progress.value.is_none());
    let invalid_before = f.app.root_project().clone();
    let before = format!("{invalid_before:?}");
    let mut repaired = invalid_before.clone();
    repaired.timeline.tracks[0].clips[0]
        .transform
        .behaviors
        .remove(1);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![remove(clip, 1)],
        },
    );
    let removal = exchange(&mut f, &send, &replies, req.clone());
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = removal.result.as_ref().unwrap()
    else {
        panic!("remove exact invalid legacy row")
    };
    let document = document.clone();
    assert_eq!(
        format!("{:?}", f.app.root_project()),
        format!("{repaired:?}")
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, req), removal);
    assert_eq!(history(&f), h);
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, req).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .behaviors[1]
            .amount
            .to_bits(),
        0x7fc00029
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
