//! Generated BMP watermark state via authenticated MCP, normal rendering/history.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection, WatermarkAnchor};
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
        panic!("root reference")
    };
    page
}
fn edited(reply: &Reply, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("watermark edit")
    };
    assert_eq!(*actual, changed);
    document.clone()
}
fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one history step")
    };
    document
}
fn enable(enabled: bool) -> Edit {
    Edit::SetWatermarkEnabled { enabled }
}
fn anchor(value: WatermarkAnchor) -> Edit {
    Edit::SetWatermarkAnchor {
        watermark_anchor: value,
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
fn bmp(path: &std::path::Path) {
    let mut bytes = vec![0_u8; 54 + 16 * 16 * 3];
    bytes[..2].copy_from_slice(b"BM");
    for (at, value) in [
        (2, 822_u32),
        (10, 54),
        (14, 40),
        (18, 16),
        (22, 16),
        (34, 768),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
    for pixel in bytes[54..].as_chunks_mut::<3>().0 {
        pixel.copy_from_slice(&[0, 255, 0]);
    }
    std::fs::write(path, bytes).unwrap();
}
fn frame(project: &ct_model::Project, shown: Option<Anchor>) {
    let rgba = ct_engine::export::render_frame(project, Time::ZERO, [64, 48], None).unwrap();
    for (anchor, x, y) in [
        (Anchor::TopLeft, 8, 8),
        (Anchor::TopRight, 52, 8),
        (Anchor::BottomLeft, 8, 36),
        (Anchor::BottomRight, 52, 36),
        (Anchor::Center, 32, 24),
    ] {
        let expected = if shown == Some(anchor) {
            [0, 255, 0, 255]
        } else {
            [20, 40, 60, 255]
        };
        let pixel = &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert!(
            pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "anchor {anchor:?}: {pixel:?}"
        );
    }
}

#[test]
fn actual_mcp_watermark_on_off_all_anchors_remove_render_retry_one_undo_reopen_and_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let image = f.path("generated-watermark.bmp");
    bmp(&image);
    let first = f.clip;
    let mut partner = None;
    let mut group = None;
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [64, 48];
        p.settings.background = [20, 40, 60, 255];
        p.settings.watermark = Some(Watermark {
            enabled: true,
            path: image.clone(),
            anchor: Anchor::BottomRight,
            size: 0.25,
            opacity: 1.0,
            margin: 4.0,
        });
        let clip = &mut p.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Color([20, 40, 60, 255]);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        p.timeline.captions.add(
            Time::from_millis(500),
            Time::from_millis(1000),
            "Retained caption".into(),
        );
        p.timeline.add_marker(Time(29), "Retained marker");
        p.timeline.add_track(1);
        p.timeline.add_track(2);
        p.timeline.add_track(3);
        let other = p
            .timeline
            .insert_clip(1, p.timeline.tracks[0].clips[0].clone())
            .unwrap();
        p.timeline.link_clips(&[first, other]).unwrap();
        partner = Some(other);
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([20, 40, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        group = Some(
            p.timeline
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
        p.timeline.tracks[2].hidden = true;
    });
    let group = group.unwrap();
    f.app.set_selection(vec![first, partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let saved_ui = ui(&f);
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    frame(&original, Some(Anchor::BottomRight));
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
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![enable(false), anchor(WatermarkAnchor::TopLeft)],
        },
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&reply, true);
    let Outcome::Edited { operations, .. } = reply.result.as_ref().unwrap() else {
        unreachable!()
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetWatermarkEnabled {},
            EditResult::SetWatermarkAnchor {}
        ]
    );
    let mut expected = original.clone();
    let wm = expected.settings.watermark.as_mut().unwrap();
    wm.enabled = false;
    wm.anchor = Anchor::TopLeft;
    assert_eq!(f.app.root_project(), &expected);
    frame(f.app.root_project(), None);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    for operations in [
        vec![enable(false), anchor(WatermarkAnchor::TopLeft)],
        vec![
            enable(true),
            anchor(WatermarkAnchor::Center),
            enable(false),
            anchor(WatermarkAnchor::TopLeft),
        ],
    ] {
        let req = next(
            &mut sequence,
            Some(&document),
            Command::EditBatch { operations },
        );
        edited(&exchange(&mut f, &send, &replies, &req), false);
        assert_eq!(history(&f), h);
    }
    for operations in [
        vec![Edit::ClearWatermark {}, enable(true)],
        vec![
            anchor(WatermarkAnchor::Center),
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
        let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
        assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
        assert_eq!(f.app.root_project(), &expected);
        assert_eq!(history(&f), h);
    }
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![enable(false)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let file = f.path("watermark-disabled.ctproj");
    f.app.doc.save_as(&file).unwrap();
    let reopened = crate::document::Document::open(&file).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    frame(reopened.root_project(), None);
    assert_eq!(ui(&f), saved_ui);
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    frame(f.app.root_project(), Some(Anchor::BottomRight));
    assert_eq!(ui(&f), saved_ui);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &expected);
    frame(f.app.root_project(), None);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![enable(true)],
        },
    );
    document = edited(&exchange(&mut f, &send, &replies, &req), true);
    expected.settings.watermark.as_mut().unwrap().enabled = true;
    for watermark_anchor in [
        WatermarkAnchor::TopLeft,
        WatermarkAnchor::TopRight,
        WatermarkAnchor::BottomLeft,
        WatermarkAnchor::BottomRight,
        WatermarkAnchor::Center,
    ] {
        let model = Anchor::from(watermark_anchor);
        let changed = expected.settings.watermark.as_ref().unwrap().anchor != model;
        let req = next(
            &mut sequence,
            Some(&document),
            Command::EditBatch {
                operations: vec![anchor(watermark_anchor)],
            },
        );
        document = edited(&exchange(&mut f, &send, &replies, &req), changed);
        expected.settings.watermark.as_mut().unwrap().anchor = model;
        assert_eq!(f.app.root_project(), &expected);
        frame(f.app.root_project(), Some(model));
    }
    let centered = expected.clone();
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearWatermark {}],
        },
    );
    document = edited(&exchange(&mut f, &send, &replies, &req), true);
    expected.settings.watermark = None;
    assert_eq!(f.app.root_project(), &expected);
    frame(f.app.root_project(), None);
    let file = f.path("watermark-cleared.ctproj");
    f.app.doc.save_as(&file).unwrap();
    let reopened = crate::document::Document::open(&file).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    frame(reopened.root_project(), None);
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearWatermark {}],
        },
    );
    edited(&exchange(&mut f, &send, &replies, &req), false);
    assert_eq!(history(&f), h);
    for operation in [enable(false), anchor(WatermarkAnchor::TopLeft)] {
        let req = next(
            &mut sequence,
            Some(&document),
            Command::EditBatch {
                operations: vec![operation],
            },
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &req)
                .result
                .unwrap_err()
                .code,
            Code::NotFound
        );
        assert_eq!(history(&f), h);
        assert!(f.app.root_project().settings.watermark.is_none());
    }
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &centered);
    frame(f.app.root_project(), Some(Anchor::Center));
    assert_eq!(ui(&f), saved_ui);
    assert_eq!(f.app.settings, settings);
    crate::ui::groups::open(&mut f.app, group);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = f.app.root_project().clone();
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![enable(true)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), h);
    assert!(f.app.doc.editor.focus(vec![]));
    f.app
        .doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[3].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![enable(true)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[3].locked = false);
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![enable(true)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert_eq!(f.app.state.project_format.draft, Some(draft));
    f.app.state.project_format.draft = None;
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human watermark gesture");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![enable(true)],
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
            operations: vec![enable(true)],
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
    // NaN/signed-zero observation occurs after all manual gesture/draft phases.
    f.app.doc.editor.apply_root_untracked(|p| {
        let wm = p.settings.watermark.as_mut().unwrap();
        wm.size = f32::from_bits(0x7fc00023);
        wm.opacity = -0.0;
        wm.margin = -0.0;
        p.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![
                enable(false),
                anchor(WatermarkAnchor::TopLeft),
                enable(true),
                anchor(WatermarkAnchor::Center),
            ],
        },
    );
    let reply = exchange(&mut f, &send, &replies, &req);
    let document = edited(&reply, false);
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearWatermark {}],
        },
    );
    let document = edited(&exchange(&mut f, &send, &replies, &req), true);
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearWatermark {}],
        },
    );
    edited(&exchange(&mut f, &send, &replies, &req), false);
    assert_eq!(history(&f), h);
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    let wm = f.app.root_project().settings.watermark.as_ref().unwrap();
    assert_eq!(wm.size.to_bits(), 0x7fc00023);
    assert_eq!(wm.opacity.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(wm.margin.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
