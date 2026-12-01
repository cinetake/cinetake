//! Actual typed/MCP hotspot positioning on generated existing custom cursor media.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipCursorReplacement, CursorBuiltinShape, DocumentRef, Edit, EditResult,
};
use ct_model::{
    Clip, ClipId, ClipSource, FrameRate, Group, MediaId, MediaItem, Project, Timeline,
    cursor::{CursorImage, CursorRecord, CursorWriter},
    cursor_edit::CursorReplacement,
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}
fn set(clip: U64, x: u64, y: u64) -> Edit {
    Edit::SetClipCursorHotspot {
        clip,
        cursor_hotspot_x_ppm: U64(x),
        cursor_hotspot_y_ppm: U64(y),
    }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn edited(reply: &Reply, changed: bool, expected: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("hotspot edit")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, expected);
    document.clone()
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
fn current(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> DocumentRef {
    let document = fresh(f, send, replies, *sequence).document;
    *sequence += 1;
    document
}
fn step(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one ordinary history step")
    };
    document
}
fn generate(
    video: &std::path::Path,
    sidecar: &std::path::Path,
    custom: &std::path::Path,
) -> ct_model::MediaInfo {
    let mut writer = ct_media::MediaWriter::create(
        video,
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
    let mut writer = CursorWriter::new(std::fs::File::create(sidecar).unwrap(), 64, 64).unwrap();
    writer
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
        writer
            .write(&CursorRecord::Move {
                t,
                x: 32.0,
                y: 32.0,
                image: 1,
                visible: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255]))
        .save(custom)
        .unwrap();
    ct_media::probe(video).unwrap()
}
fn pixels(project: &Project, shifted: bool) {
    let rgba =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 64], None).unwrap();
    assert_eq!(rgba.len(), 64 * 64 * 4);
    // Existing custom cursor uses hotspot*(dimension-1): at (32,32), an8x8
    // image moves from [32,40) to [25,33) when both fractions change0->1.
    for (x, y, green) in [
        (27_usize, 27_usize, shifted),
        (37, 37, !shifted),
        (32, 32, true),
        (2, 2, false),
    ] {
        let expected = if green {
            [0, 255, 0, 255]
        } else {
            [0, 0, 0, 255]
        };
        let actual = &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "custom cursor shifted={shifted} ({x},{y}): {actual:?}"
        );
    }
}
fn replacement(project: &mut Project, hotspot: [f32; 2]) {
    let Some(CursorReplacement::Custom { hotspot: saved, .. }) =
        &mut project.timeline.tracks[0].clips[0].cursor.replacement
    else {
        unreachable!()
    };
    *saved = hotspot;
}

#[test]
fn actual_mcp_custom_cursor_hotspot_pixels_one_undo_retry_reopen_mixed_family_repair_and_scope_guards()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let video = f.path("generated-hotspot-screen.mkv");
    let sidecar = f.path("generated-hotspot.ctcursor");
    let custom = f.path("generated-existing-custom.png");
    let info = generate(&video, &sidecar, &custom);
    let stream = info.video[0].index;
    let video_bytes = std::fs::read(&video).unwrap();
    let sidecar_bytes = std::fs::read(&sidecar).unwrap();
    let custom_bytes = std::fs::read(&custom).unwrap();
    let custom_modified = std::fs::metadata(&custom).unwrap().modified().unwrap();
    let id = f.clip;
    let clip = U64(id.0);
    let child = ClipId(701);
    let mut partner = None;
    let mut group = None;
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.canvas = [64, 64];
        project.settings.background = [0, 0, 0, 255];
        project.media.push(MediaItem {
            id: MediaId(901),
            path: video.clone(),
            name: "Generated recorded screen".into(),
            info,
            cursor: Some(sidecar.clone()),
            provenance: None,
        });
        let target = &mut project.timeline.tracks[0].clips[0];
        target.source = ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(stream),
            audio_stream: None,
        };
        target.source_len = Some(Time::from_millis(2000));
        target.cursor.replacement = Some(CursorReplacement::Custom {
            path: custom.clone(),
            hotspot: [0.0, 0.0],
        });
        target.cursor.smoothing = -0.0;
        target.audio.volume.set_at(Time(17), 0.25, true);
        project.timeline.add_track(1);
        let other = project
            .timeline
            .insert_clip(1, project.timeline.tracks[0].clips[0].clone())
            .unwrap();
        project.timeline.link_clips(&[id, other]).unwrap();
        project.timeline.tracks[1].hidden = true;
        partner = Some(other);
        let mut nested = Timeline::with_tracks(1);
        let mut target = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Media {
                media: MediaId(901),
                video_stream: Some(stream),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_millis(2000)),
        );
        target.id = child;
        target.cursor.replacement = Some(CursorReplacement::Custom {
            path: custom.clone(),
            hotspot: [0.0, 0.0],
        });
        nested.insert_clip(0, target).unwrap();
        project.timeline.add_track(2);
        group = Some(
            project
                .timeline
                .insert_clip(
                    2,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(nested))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[2].hidden = true;
        project.timeline.add_marker(Time(23), "Retained marker");
    });
    let group = group.unwrap();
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
    pixels(&original, false);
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
    let initial = current(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let change = next(
        &mut sequence,
        Some(&initial),
        batch(vec![set(clip, 1000000, 1000000)]),
    );
    let changed = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&changed, true, &[EditResult::SetClipCursorHotspot { clip }]);
    assert_eq!(history(&f).0, h.0 + 1);
    let mut expected = original.clone();
    replacement(&mut expected, [1.0, 1.0]);
    assert_eq!(f.app.root_project(), &expected);
    pixels(f.app.root_project(), true);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(history(&f), h);
    for operations in [
        vec![set(clip, 1000000, 1000000)],
        vec![set(clip, 0, 0), set(clip, 1000000, 1000000)],
    ] {
        let results = vec![EditResult::SetClipCursorHotspot { clip }; operations.len()];
        let equal = next(&mut sequence, Some(&document), batch(operations));
        edited(&exchange(&mut f, &send, &replies, &equal), false, &results);
        assert_eq!(history(&f), h);
    }
    for operations in [
        vec![
            Edit::SetClipCursorBuiltin {
                clip,
                cursor_shape: CursorBuiltinShape::Arrow,
            },
            set(clip, 0, 0),
        ],
        vec![set(clip, 0, 0), set(U64(u64::MAX), 0, 0)],
    ] {
        let expected_code = if matches!(operations[0], Edit::SetClipCursorBuiltin { .. }) {
            Code::InvalidEdit
        } else {
            Code::NotFound
        };
        let rollback = next(&mut sequence, Some(&document), batch(operations));
        let error = exchange(&mut f, &send, &replies, &rollback)
            .result
            .unwrap_err();
        assert_eq!((error.code, error.operation), (expected_code, Some(1)));
        assert_eq!(f.app.root_project(), &expected);
        assert_eq!(history(&f), h);
    }
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        read.clips
            .iter()
            .find(|row| row.id == clip)
            .unwrap()
            .cursor_replacement,
        Some(ClipCursorReplacement::Custom {
            hotspot: [
                Some(crate::automation::protocol::ClipPoseValue::from_saved(1.0).unwrap()),
                Some(crate::automation::protocol::ClipPoseValue::from_saved(1.0).unwrap())
            ]
        })
    );
    let path = f.path("custom-hotspot.ctproj");
    f.app.doc.save_as(&path).unwrap();
    let reopened = crate::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(Project::load(&path).unwrap(), expected);
    pixels(reopened.root_project(), true);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    document = step(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    pixels(f.app.root_project(), false);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    document = step(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &expected);
    let mixed = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            set(clip, 0, 0),
            Edit::ClearClipCursorReplacement { clip },
            Edit::SetClipCursorBuiltin {
                clip,
                cursor_shape: CursorBuiltinShape::Ring,
            },
        ]),
    );
    let mixed_reply = exchange(&mut f, &send, &replies, &mixed);
    document = edited(
        &mixed_reply,
        true,
        &[
            EditResult::SetClipCursorHotspot { clip },
            EditResult::ClearClipCursorReplacement { clip },
            EditResult::SetClipCursorBuiltin { clip },
        ],
    );
    assert!(matches!(
        f.app.project().timeline.tracks[0].clips[0]
            .cursor
            .replacement,
        Some(CursorReplacement::BuiltIn(
            ct_model::cursor_edit::BuiltInCursor::Ring
        ))
    ));
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    step(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &expected);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &mixed), mixed_reply);
    assert_eq!(history(&f), h);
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
    assert_eq!(f.app.doc.editor.owner(), owner);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].cursor.scale = f32::from_bits(0x7fc00017)
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let net = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(clip, 0, 0), set(clip, 1000000, 1000000)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &net),
        false,
        &[
            EditResult::SetClipCursorHotspot { clip },
            EditResult::SetClipCursorHotspot { clip },
        ],
    );
    assert_eq!(history(&f), h);
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].clips[0].cursor.scale = 1.0);
    f.app.doc.editor.apply_root_untracked(|project| {
        replacement(project, [f32::from_bits(0x7fc00029), f32::INFINITY])
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let repair = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(clip, 1000000, 1000000)]),
    );
    document = edited(
        &exchange(&mut f, &send, &replies, &repair),
        true,
        &[EditResult::SetClipCursorHotspot { clip }],
    );
    assert_eq!(f.app.root_project(), &expected);
    pixels(f.app.root_project(), true);
    for live in [false, true] {
        if live {
            let undo = f.app.doc.editor.undo_id();
            f.app
                .reopen_live_edit(undo, "Hotspot edit cannot finish this human gesture");
        } else {
            f.app.state.pending = Some(crate::app::Pending::Quit);
        }
        let h = history(&f);
        let busy = next(
            &mut sequence,
            Some(&document),
            batch(vec![set(clip, 1000000, 1000000)]),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &busy)
                .result
                .unwrap_err()
                .code,
            Code::Busy
        );
        assert_eq!(history(&f), h);
        if live {
            assert!(f.app.has_open_live_edit());
            f.app.finish_live_edit();
        } else {
            assert!(f.app.state.pending.is_some());
            f.app.state.pending = None;
        }
    }
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    document = current(&mut f, &send, &replies, &mut sequence);
    let locked = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(clip, 1000000, 1000000)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &locked)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    document = current(&mut f, &send, &replies, &mut sequence);
    let root = document.clone();
    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.state.selection = vec![child];
    document = current(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let stale = next(
        &mut sequence,
        Some(&root),
        batch(vec![set(U64(child.0), 0, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let equal = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(U64(child.0), 0, 0)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[EditResult::SetClipCursorHotspot { clip: U64(child.0) }],
    );
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    document = current(&mut f, &send, &replies, &mut sequence);
    let locked = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(U64(child.0), 0, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &locked)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[2].locked = false;
        project.timeline.tracks[2].clips[0].duration = Time::from_millis(3000);
        project.timeline.tracks[2].clips[0].source_len = Some(Time::from_millis(3000));
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let fixed = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(U64(child.0), 0, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &fixed)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&f), h);
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(std::fs::read(&video).unwrap(), video_bytes);
    assert_eq!(std::fs::read(&sidecar).unwrap(), sidecar_bytes);
    assert_eq!(std::fs::read(&custom).unwrap(), custom_bytes);
    assert_eq!(
        std::fs::metadata(&custom).unwrap().modified().unwrap(),
        custom_modified
    );
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
