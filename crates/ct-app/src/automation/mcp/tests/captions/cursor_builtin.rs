//! Actual saved builtin/Original route on generated recorded-cursor media.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipCursorReplacement, CursorBuiltinShape, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    ClipSource, FrameRate, MediaId, MediaItem, Project,
    cursor::{CursorImage, CursorRecord, CursorWriter},
    cursor_edit::{BuiltInCursor, CursorReplacement},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut r = request(*sequence);
    *sequence += 1;
    r.document = document.cloned();
    r.command = command;
    r
}
fn set(clip: U64, cursor_shape: CursorBuiltinShape) -> Edit {
    Edit::SetClipCursorBuiltin { clip, cursor_shape }
}
fn clear(clip: U64) -> Edit {
    Edit::ClearClipCursorReplacement { clip }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}
fn edited(reply: &Reply, changed: bool, results: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("cursor replacement edit")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, results);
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
fn raw(page: &Inspection, id: U64) -> &ClipCursorReplacement {
    page.clips
        .iter()
        .find(|row| row.id == id)
        .unwrap()
        .cursor_replacement
        .as_ref()
        .unwrap()
}
fn generate(source: &std::path::Path, sidecar: &std::path::Path) -> ct_model::MediaInfo {
    let mut writer = ct_media::MediaWriter::create(
        source,
        Some(&ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width: 64,
            height: 64,
            frame_rate: FrameRate::FPS_30,
            rate: ct_media::RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
    )
    .unwrap();
    for _ in 0..60 {
        writer
            .write_video(&[0, 0, 0, 255].repeat(64 * 64), 64, 64)
            .unwrap();
    }
    writer.finish().unwrap();
    let mut cursor = CursorWriter::new(std::fs::File::create(sidecar).unwrap(), 64, 64).unwrap();
    cursor
        .image(
            1,
            &CursorImage {
                width: 4,
                height: 4,
                hotspot: [0, 0],
                rgba: [255, 0, 0, 255].repeat(16),
            },
        )
        .unwrap();
    for t in [Time::ZERO, Time::from_millis(2000)] {
        cursor
            .write(&CursorRecord::Move {
                t,
                x: 32.0,
                y: 32.0,
                image: 1,
                visible: true,
            })
            .unwrap();
    }
    cursor.flush().unwrap();
    ct_media::probe(source).unwrap()
}
fn pixels(project: &Project, shape: Option<CursorBuiltinShape>) {
    let rgba =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 64], None).unwrap();
    assert_eq!(rgba.len(), 64 * 64 * 4);
    // Fixed from existing procedural assets: original is a red4x4 bitmap;
    // Arrow white interior, Ring white radius11, Crosshair4x4 coverage12/16.
    let (x, y, color) = match shape {
        None => (33usize, 33usize, [255, 0, 0, 255]),
        Some(CursorBuiltinShape::Arrow) => (37, 39, [255; 4]),
        Some(CursorBuiltinShape::Ring) => (43, 32, [255; 4]),
        Some(CursorBuiltinShape::Crosshair) => (32, 22, [191, 191, 191, 255]),
    };
    let actual = &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
    assert!(
        actual.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2),
        "{shape:?} ({x},{y}): {actual:?} versus{color:?}"
    );
    assert_eq!(
        &rgba[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &[0, 0, 0, 255]
    );
    if shape == Some(CursorBuiltinShape::Ring) {
        assert_eq!(
            &rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4],
            &[0, 0, 0, 255]
        );
    }
}

#[test]
fn actual_mcp_cursor_builtin_raw_render_retry_atomic_undo_reopen_and_custom_recovery() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("generated-recorded-screen.mkv");
    let sidecar = f.path("generated-recorded-cursor.ctcursor");
    let info = generate(&source, &sidecar);
    let video = info.video[0].index;
    let source_bytes = std::fs::read(&source).unwrap();
    let sidecar_bytes = std::fs::read(&sidecar).unwrap();
    let id = f.clip;
    let clip = U64(id.0);
    let owner = f.app.doc.editor.owner();
    let mut partner = None;
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [64, 64];
        p.settings.background = [0, 0, 0, 255];
        p.media.push(MediaItem {
            id: MediaId(901),
            path: source.clone(),
            name: "Generated recorded screen".into(),
            info,
            cursor: Some(sidecar.clone()),
            provenance: None,
        });
        let c = &mut p.timeline.tracks[0].clips[0];
        c.source = ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(video),
            audio_stream: None,
        };
        c.source_len = Some(Time::from_millis(2000));
        c.cursor.smoothing = -0.0;
        c.audio.volume.set_at(Time(17), 0.25, true);
        p.timeline.add_track(1);
        let other = p
            .timeline
            .insert_clip(1, p.timeline.tracks[0].clips[0].clone())
            .unwrap();
        p.timeline.link_clips(&[id, other]).unwrap();
        p.timeline.tracks[1].hidden = true;
        partner = Some(other);
        p.timeline.add_marker(Time(23), "Retained marker");
    });
    f.app.set_selection(vec![id, partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    pixels(&original, None);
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    for tag in ["set_clip_cursor_builtin", "clear_clip_cursor_replacement"] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(tag))
        );
    }
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(raw(&initial, clip), &ClipCursorReplacement::None {});
    let change = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![set(clip, CursorBuiltinShape::Ring)]),
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&reply, true, &[EditResult::SetClipCursorBuiltin { clip }]);
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.replacement =
        Some(CursorReplacement::BuiltIn(BuiltInCursor::Ring));
    assert_eq!(f.app.root_project(), &expected);
    pixels(f.app.root_project(), Some(CursorBuiltinShape::Ring));
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    for operations in [
        vec![set(clip, CursorBuiltinShape::Ring)],
        vec![clear(clip), set(clip, CursorBuiltinShape::Ring)],
    ] {
        let results = operations
            .iter()
            .map(|op| match op {
                Edit::ClearClipCursorReplacement { .. } => {
                    EditResult::ClearClipCursorReplacement { clip }
                }
                _ => EditResult::SetClipCursorBuiltin { clip },
            })
            .collect::<Vec<_>>();
        let req = next(&mut sequence, Some(&document), batch(operations));
        edited(&exchange(&mut f, &send, &replies, &req), false, &results);
        assert_eq!(history(&f), h);
    }
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        raw(&read, clip),
        &ClipCursorReplacement::Builtin {
            shape: CursorBuiltinShape::Ring
        }
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            set(clip, CursorBuiltinShape::Arrow),
            clear(U64(u64::MAX)),
        ]),
    );
    let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![clear(clip)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let saved = f.path("saved-ring.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    pixels(reopened.root_project(), Some(CursorBuiltinShape::Ring));
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    pixels(f.app.root_project(), None);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &expected);
    for shape in [CursorBuiltinShape::Arrow, CursorBuiltinShape::Crosshair] {
        let req = next(
            &mut sequence,
            Some(&document),
            batch(vec![set(clip, shape)]),
        );
        document = edited(
            &exchange(&mut f, &send, &replies, &req),
            true,
            &[EditResult::SetClipCursorBuiltin { clip }],
        );
        expected.timeline.tracks[0].clips[0].cursor.replacement =
            Some(CursorReplacement::BuiltIn(shape.into()));
        assert_eq!(f.app.root_project(), &expected);
        pixels(f.app.root_project(), Some(shape));
        let read = fresh(&mut f, &send, &replies, sequence);
        sequence += 1;
        assert_eq!(raw(&read, clip), &ClipCursorReplacement::Builtin { shape });
    }
    let req = next(&mut sequence, Some(&document), batch(vec![clear(clip)]));
    document = edited(
        &exchange(&mut f, &send, &replies, &req),
        true,
        &[EditResult::ClearClipCursorReplacement { clip }],
    );
    assert_eq!(f.app.root_project(), &original);
    pixels(f.app.root_project(), None);
    let h = history(&f);
    let req = next(&mut sequence, Some(&document), batch(vec![clear(clip)]));
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[EditResult::ClearClipCursorReplacement { clip }],
    );
    assert_eq!(history(&f), h);
    let saved = f.path("saved-original.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![clear(clip)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = false);
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human cursor gesture");
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![clear(clip)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.finish_live_edit();
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![clear(clip)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    // Invalid custom recovery is pure saved data. No render or asset lookup is
    // requested while this old custom slot is present.
    let unavailable = f.path("never-created-custom.png");
    f.app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
            path: unavailable.clone(),
            hotspot: [f32::NAN, -0.0],
        })
    });
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let value = serde_json::to_value(raw(&read, clip)).unwrap();
    assert_eq!(value, json!({"kind":"custom","hotspot":[null,"-0"]}));
    assert!(!value.to_string().contains("never-created"));
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![clear(clip)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        true,
        &[EditResult::ClearClipCursorReplacement { clip }],
    );
    assert!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .cursor
            .replacement
            .is_none()
    );
    assert!(!unavailable.exists());
    f.app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].cursor.scale = f32::from_bits(0x7fc00017)
    });
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![set(clip, CursorBuiltinShape::Arrow), clear(clip)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[
            EditResult::SetClipCursorBuiltin { clip },
            EditResult::ClearClipCursorReplacement { clip },
        ],
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .cursor
            .scale
            .to_bits(),
        0x7fc00017
    );
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(std::fs::read(&sidecar).unwrap(), sidecar_bytes);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
