//! Authenticated indexed geometry edits preserve the existing custom progress.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64, Inspection};
use ct_model::{Animatable, Easing, Keyframe, motion::MotionPath};
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    send.send(lines(&[call(100, request)])).unwrap();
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
        panic!("inspect")
    };
    page
}
fn set(clip: U64, index: u64, x: i64, y: i64) -> Edit {
    Edit::SetClipMotionPoint {
        clip,
        index: U64(index),
        x_millipixels: I64(x),
        y_millipixels: I64(y),
    }
}
fn insert(clip: U64, index: u64, x: i64, y: i64) -> Edit {
    Edit::InsertClipMotionPoint {
        clip,
        index: U64(index),
        x_millipixels: I64(x),
        y_millipixels: I64(y),
    }
}
fn remove(clip: U64, index: u64) -> Edit {
    Edit::RemoveClipMotionPoint {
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
fn actual_mcp_motion_points_preserve_custom_progress_noop_rollback_undo_retry_reopen_and_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let mut project = f.app.root_project().clone();
    let mut child = project.timeline.clone();
    let original_clip = &mut child.tracks[0].clips[0];
    original_clip.transform.motion_path = Some(MotionPath {
        points: vec![[-0.0, 0.0], [200.0, 0.0]],
        progress: Animatable {
            value: 0.125,
            keyframes: vec![
                Keyframe {
                    time: Time(-7),
                    value: 0.25,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time::from_millis(2000) + Time(1),
                    value: 0.85,
                    easing: Easing::EaseOut,
                },
            ],
        },
    });
    original_clip
        .transform
        .position
        .set_at(Time(17), [3.0, -4.0], true);
    original_clip.audio.fade_in = Time(101);
    original_clip.audio.keep_pitch = false;
    child.add_track(1);
    let partner = child
        .insert_clip(1, child.tracks[0].clips[0].clone())
        .unwrap();
    child.link_clips(&[f.clip, partner]).unwrap();
    project.timeline = ct_model::Timeline::with_tracks(1);
    let group = project
        .timeline
        .insert_clip(
            0,
            ct_model::Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ct_model::ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    f.app
        .doc
        .editor
        .apply_root_untracked(|saved| *saved = project);
    crate::ui::groups::open(&mut f.app, group);
    f.app.set_selection(vec![f.clip, partner]);
    f.app.state.playhead = Time(31);
    f.app.state.timeline.range = Some((Time(1), Time(111)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.doc.editor.path().to_vec(),
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let clip = U64(f.clip.0);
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
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![
                set(clip, 0, 0, 10000),
                insert(clip, 1, 100000, 20000),
                remove(clip, 2),
            ],
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("geometry batch")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![
            EditResult::SetClipMotionPoint {
                clip,
                index: U64(0)
            },
            EditResult::InsertClipMotionPoint {
                clip,
                index: U64(1)
            },
            EditResult::RemoveClipMotionPoint {
                clip,
                index: U64(2)
            }
        ]
    );
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .points = vec![[-0.0, 10.0], [100.0, 20.0]];
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points[0][0]
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    for operations in [
        vec![set(clip, 0, 0, 10000)],
        vec![insert(clip, 0, 1000, 2000), remove(clip, 0)],
    ] {
        let req = next(
            &mut sequence,
            Some(&document),
            Command::EditBatch { operations },
        );
        assert!(matches!(
            exchange(&mut f, &send, &replies, &req).result,
            Ok(Outcome::Edited { changed: false, .. })
        ));
        assert_eq!(history(&f), h);
        assert_eq!(f.app.root_project(), &expected);
    }
    for operations in [
        vec![set(clip, 0, 1, 2), remove(clip, u64::MAX)],
        vec![
            remove(clip, 0),
            Edit::RenameClip {
                clip: U64(u64::MAX),
                name: None,
            },
        ],
    ] {
        let req = next(
            &mut sequence,
            Some(&document),
            Command::EditBatch { operations },
        );
        let failure = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
        assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
        assert_eq!(history(&f), h);
        assert_eq!(f.app.root_project(), &expected);
    }
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let saved = f.path("motion-points.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.doc.editor.path().to_vec()
        ),
        ui,
        "canonical linked UI state before history"
    );
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let noop = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].clips[0].audio.volume.value = 1.0);
    assert_eq!(f.app.root_project(), &expected);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let empty = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![remove(clip, 0), remove(clip, 0)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &empty).result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut emptied = expected.clone();
    emptied.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .points
        .clear();
    assert_eq!(f.app.root_project(), &emptied);
    let saved = f.path("empty-motion-points.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &emptied
    );
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let undo = next(&mut sequence, Some(&read.document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = false);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert_eq!(history(&f), h);
    assert_eq!(f.app.state.pending, Some(crate::app::Pending::Quit));
    f.app.state.pending = None;
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let undo_id = f.app.doc.editor.undo_id();
    assert!(undo_id.is_some());
    f.app.reopen_live_edit(undo_id, "Human point editing");
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(history(&f), h);
    f.app.finish_live_edit();
    f.app.doc.editor.apply_root_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.duration = Time::from_millis(3000);
        clip.source_len = Some(clip.duration);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, 0, 0, 10000)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
