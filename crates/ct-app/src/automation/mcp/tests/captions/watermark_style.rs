//! Authenticated style edits use an already-saved generated BMP, never a path input.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection};
use ct_model::{
    Clip, ClipSource, Group, Timeline,
    project::{Anchor, Watermark},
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
        panic!("inspect")
    };
    page
}
fn set(size: u64, opacity: u64, margin: u64) -> Edit {
    Edit::SetWatermarkStyle {
        size_ppm: U64(size),
        opacity_ppm: U64(opacity),
        margin_millipixels: U64(margin),
    }
}
fn changed() -> Edit {
    set(200000, 500000, 4000)
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn bmp() -> Vec<u8> {
    let mut bytes = vec![0_u8; 54];
    bytes[0..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&102_u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&54_u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40_u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&4_i32.to_le_bytes());
    bytes[22..26].copy_from_slice(&4_i32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
    bytes[34..38].copy_from_slice(&48_u32.to_le_bytes());
    for _ in 0..16 {
        bytes.extend_from_slice(&[0, 0, 255]);
    }
    bytes
}
fn frame(project: &ct_model::Project, after: bool) {
    let pixels = ct_engine::export::render_frame(project, Time::ZERO, [100, 80], None).unwrap();
    assert_eq!(pixels.len(), 100 * 80 * 4);
    let probes = if after {
        vec![(3, 3, 0), (5, 5, 128), (20, 20, 128), (70, 60, 0)]
    } else {
        vec![(3, 3, 255), (5, 5, 255), (20, 20, 0), (70, 60, 0)]
    };
    for (x, y, red) in probes {
        let at = (y * 100 + x) * 4;
        let expected = [red, 0, 0, 255];
        assert!(
            pixels[at..at + 4]
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "literal watermark pixel ({x},{y}): {:?}",
            &pixels[at..at + 4]
        );
    }
}
#[test]
fn actual_mcp_existing_watermark_style_pixels_noop_rollback_undo_retry_reopen_and_refusals() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let path = f.path("existing-generated-red.bmp");
    let bytes = bmp();
    std::fs::write(&path, &bytes).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut group = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [100, 80];
        project.settings.background = [0, 0, 0, 255];
        project.settings.watermark = Some(Watermark {
            enabled: true,
            path: path.clone(),
            anchor: Anchor::TopLeft,
            size: 0.1,
            opacity: 1.0,
            margin: 2.0,
        });
        project.timeline.tracks[0].clips[0].source = ClipSource::Color([0, 0, 0, 255]);
        project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(500),
            "Retained caption".into(),
        );
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([0, 0, 0, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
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
    frame(&original, false);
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
            operations: vec![changed()],
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("style edit")
    };
    let document = document.clone();
    assert_eq!(operations, &vec![EditResult::SetWatermarkStyle {}]);
    let mut expected = original.clone();
    let watermark = expected.settings.watermark.as_mut().unwrap();
    watermark.size = 0.2;
    watermark.opacity = 0.5;
    watermark.margin = 4.0;
    assert_eq!(f.app.root_project(), &expected);
    frame(f.app.root_project(), true);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    for operations in [vec![changed()], vec![set(300000, 1000000, 0), changed()]] {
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
                set(100000, 0, 0),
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
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let saved = f.path("watermark-style.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    frame(reopened.root_project(), true);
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
    frame(f.app.root_project(), false);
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
            operations: vec![changed()],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    let saved = expected.settings.watermark.as_ref().unwrap();
    let mixed = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![
                Edit::SetWatermarkEnabled {
                    enabled: !saved.enabled,
                },
                set(300000, 1000000, 0),
                Edit::SetWatermarkAnchor {
                    watermark_anchor: crate::automation::protocol::WatermarkAnchor::Center,
                },
                changed(),
                Edit::SetWatermarkEnabled {
                    enabled: saved.enabled,
                },
                Edit::SetWatermarkAnchor {
                    watermark_anchor: saved.anchor.into(),
                },
            ],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &mixed).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].clips[0].audio.volume.value = 1.0);
    assert_eq!(f.app.root_project(), &expected);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.settings.watermark = None);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let absent = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &absent)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert!(f.app.root_project().settings.watermark.is_none());
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.watermark = expected.settings.watermark.clone()
    });
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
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
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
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
    assert_eq!(f.app.state.project_format.draft, Some(draft));
    f.app.state.project_format.draft = None;
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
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
    let id = f.app.doc.editor.undo_id();
    assert!(id.is_some());
    f.app.reopen_live_edit(id, "Human watermark style");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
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
    let h = history(&f);
    let before = f.app.root_project().clone();
    let focus = f.app.doc.editor.path().to_vec();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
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
    assert_eq!(f.app.doc.editor.path(), focus);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(
        f.app
            .root_project()
            .settings
            .watermark
            .as_ref()
            .unwrap()
            .path,
        path
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
