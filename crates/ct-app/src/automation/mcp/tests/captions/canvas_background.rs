//! Authenticated root canvas color, ordinary generated Color rendering and history.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection};
use ct_model::{Clip, ClipId, ClipSource, Group, Timeline};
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
        panic!("inspect")
    };
    page
}
fn set(rgba: [u8; 4]) -> Edit {
    Edit::SetCanvasBackground { rgba }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn check_frame(project: &ct_model::Project, background: [u8; 4]) {
    let frame = ct_engine::export::render_frame(project, Time::ZERO, [64, 48], None).unwrap();
    for (x, y, expected) in [
        (2, 2, background),
        (62, 46, background),
        (32, 24, [255, 0, 0, 255]),
    ] {
        let pixel = &frame[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert!(
            pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "literal canvas pixel ({x},{y}): {pixel:?}"
        );
    }
}
#[test]
fn actual_mcp_canvas_background_root_color_render_noop_retry_undo_reopen_and_read_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let mut group = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 48];
        project.settings.background = [0, 0, 0, 255];
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Color([255, 0, 0, 255]);
        clip.transform.scale.value = 0.5;
        project.timeline.captions.add(
            Time::from_millis(500),
            Time::from_millis(1000),
            "Retained caption".into(),
        );
        let mut child = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([0, 255, 0, 255]),
            Time::ZERO,
            None,
        );
        clip.id = ClipId(701);
        child.insert_clip(0, clip).unwrap();
        let mut saved_group = Group::new(child);
        saved_group.canvas = Some([32, 24]);
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(saved_group)),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].hidden = true;
        project.timeline.add_track(2);
    });
    let group = group.unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time(17);
    f.app.state.timeline.range = Some((Time(1), Time(111)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    check_frame(&original, [0, 0, 0, 255]);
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
    assert_eq!(initial.canvas_background, Some([0, 0, 0, 255]));
    let color = [32, 64, 96, 255];
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(color)],
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("canvas edit")
    };
    let document = document.clone();
    assert_eq!(operations, &vec![EditResult::SetCanvasBackground {}]);
    let mut expected = original.clone();
    expected.settings.background = color;
    assert_eq!(f.app.root_project(), &expected);
    check_frame(f.app.root_project(), color);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    for operations in [vec![set(color)], vec![set([99, 88, 77, 0]), set(color)]] {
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
    let rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                set([1, 2, 3, 4]),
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
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &expected);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(color)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let saved = f.path("canvas-background.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    check_frame(reopened.root_project(), color);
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
    check_frame(f.app.root_project(), [0, 0, 0, 255]);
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
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    // A pure no-op bypasses unrelated legacy NaN snapshot equality.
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
            operations: vec![set(color)],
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
    // Even an empty unrelated root track blocks equality; inspection stays available.
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(read.canvas_background, Some(color));
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(color)],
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
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = false);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(read.busy);
    assert_eq!(read.canvas_background, Some(color));
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(color)],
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
    f.app.state.pending = None;
    let id = f.app.doc.editor.undo_id();
    assert!(id.is_some());
    f.app.reopen_live_edit(id, "Human canvas color");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(color)],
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
    assert!(f.app.doc.editor.focus(vec![group]));
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(read.canvas, [32, 24]);
    assert_eq!(read.canvas_background, Some(color));
    let h = history(&f);
    let before = f.app.root_project().clone();
    let child_ui = (
        f.app.doc.editor.path().to_vec(),
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(color)],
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
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(
        (
            f.app.doc.editor.path().to_vec(),
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        child_ui
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = true);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let h = history(&f);
    let before = f.app.root_project().clone();
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(read.busy && read.scope_locked);
    assert_eq!(read.canvas_background, Some(color));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.state.pending, Some(crate::app::Pending::Quit));
    f.app.state.pending = None;
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
