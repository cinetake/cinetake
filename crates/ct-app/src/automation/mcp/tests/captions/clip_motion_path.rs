//! Authenticated Client/MCP whole-path replacement/removal and normal history.
use super::*;
use crate::automation::protocol::{
    ClipMotionPathInfo, DocumentRef, Edit, EditResult, I64, Inspection, MotionPathPoint,
    TransitionEasing,
};
use ct_model::{Easing, motion::MotionPath};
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
        panic!("inspection")
    };
    page
}
fn set(clip: U64) -> Edit {
    Edit::SetClipMotionPath {
        clip,
        points: [(0, 0), (100000, 0), (200000, 0)]
            .into_iter()
            .map(|(x, y)| MotionPathPoint {
                x_millipixels: I64(x),
                y_millipixels: I64(y),
            })
            .collect(),
        easing: TransitionEasing::Linear,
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
fn actual_mcp_motion_path_set_clear_noop_retry_atomic_undo_save_reopen_and_focused_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let fixture_clip = f.clip;
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.transform.position.set_at(Time(17), [3.0, -4.0], true);
        clip.transform.rotation.set_at(Time(31), 12.5, true);
        clip.transform.opacity.set_at(Time(43), 0.75, true);
        clip.audio.volume.set_at(Time(59), 0.25, true);
        clip.audio.fade_in = Time(101);
        clip.audio.fade_out = Time(203);
        clip.audio.keep_pitch = false;
        let mut path = MotionPath::new(vec![[-3.0, 4.0], [9.0, 12.0]], clip.duration);
        path.progress.value = 0.125;
        path.progress.keyframes[0].time = Time(-7);
        path.progress.keyframes[0].value = 0.25;
        path.progress.keyframes[0].easing = Easing::Hold;
        clip.transform.motion_path = Some(path);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
        project.timeline.add_track(1);
        let partner = project
            .timeline
            .insert_clip(1, project.timeline.tracks[0].clips[0].clone())
            .unwrap();
        project
            .timeline
            .link_clips(&[fixture_clip, partner])
            .unwrap();
    });
    let mut project = f.app.root_project().clone();
    let child = project.timeline.clone();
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
    // Start at the ordinary linked-selection fixed point restored by history.
    f.app
        .set_selection(f.app.project().timeline.edit_group_ids(&[f.clip]));
    f.app.state.playhead = Time::from_millis(125) + Time(7);
    f.app.state.timeline.range = Some((Time(1), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.state.preview_time,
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
    let ClipMotionPathInfo::Saved {
        point_count,
        progress,
        ..
    } = initial.clips[0].motion_path.as_ref().unwrap()
    else {
        panic!("raw old path")
    };
    assert_eq!(*point_count, U64(2));
    assert_eq!(progress.value.as_ref().unwrap().as_str(), "0.125");
    assert_eq!(progress.keys[0].time, I64(-7));
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("path replacement")
    };
    assert_eq!(operations, &vec![EditResult::SetClipMotionPath { clip }]);
    let document = document.clone();
    let mut expected = original.clone();
    let mut path = MotionPath::new(
        vec![[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]],
        Time::from_millis(2000),
    );
    path.set_easing(Easing::Linear);
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .transform
        .motion_path = Some(path);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only containing clip's complete path changed"
    );
    let path = f.app.project().timeline.tracks[0].clips[0]
        .transform
        .motion_path
        .as_ref()
        .unwrap();
    assert_eq!(path.at(Time::from_millis(500)), [43.75, 0.0]);
    assert_eq!(path.at(Time::from_millis(1000)), [100.0, 0.0]);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    let noop = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::ClearClipMotionPath { clip },
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: None,
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let pure_rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::ClearClipMotionPath { clip },
                Edit::ClearClipMotionPath {
                    clip: U64(u64::MAX),
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &pure_rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let ClipMotionPathInfo::Saved {
        point_count,
        points,
        progress,
        ..
    } = read.clips[0].motion_path.as_ref().unwrap()
    else {
        panic!("new raw path")
    };
    assert_eq!(*point_count, U64(3));
    assert_eq!(points[1][0].as_ref().unwrap().as_str(), "100");
    assert_eq!(progress.value.as_ref().unwrap().as_str(), "0");
    assert_eq!(progress.key_count, U64(2));
    assert_eq!(progress.keys[0].time, I64(0));
    assert_eq!(progress.keys[0].easing, TransitionEasing::Linear);
    let saved = f.path("motion-path.ctproj");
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
            f.app.state.preview_time,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
    let undo = next(&mut sequence, Some(&read.document), Command::Undo {});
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
    // Pure path equality excludes unrelated legacy NaN before editor snapshot equality.
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let noop = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip)],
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
    let clear = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipMotionPath { clip }],
        },
    );
    let cleared_receipt = exchange(&mut f, &send, &replies, &clear);
    assert!(matches!(
        &cleared_receipt.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut cleared = expected.clone();
    cleared.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .transform
        .motion_path = None;
    assert_eq!(f.app.root_project(), &cleared);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(read.clips[0].motion_path, Some(ClipMotionPathInfo::None {}));
    let noop = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipMotionPath { clip }],
        },
    );
    let h = history(&f);
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), cleared_receipt);
    let net_noop = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip), Edit::ClearClipMotionPath { clip }],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &net_noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &cleared);
    let undo = next(&mut sequence, Some(&read.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("clear Undo")
    };
    assert_eq!(f.app.root_project(), &expected);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &cleared);
    let saved_clear = f.path("motion-path-cleared.ctproj");
    f.app.doc.save_as(&saved_clear).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved_clear)
            .unwrap()
            .root_project(),
        &cleared
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.state.preview_time,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
    // Local/ancestor locks, live edits and stale wrapper fixed points guard even equality.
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
            operations: vec![Edit::ClearClipMotionPath { clip }],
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
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(id, "Human motion edit");
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipMotionPath { clip }],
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
        let wrapper = &mut project.timeline.tracks[0].clips[0];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipMotionPath { clip }],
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
            operations: vec![Edit::ClearClipMotionPath { clip }],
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
