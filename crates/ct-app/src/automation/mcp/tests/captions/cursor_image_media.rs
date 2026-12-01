//! Existing UI-approved native import, then real Client/MCP cursor binding.
use super::*;
use crate::automation::protocol::{ClipCursorReplacement, DocumentRef, Edit, Inspection};
use ct_model::{
    Clip, ClipId, ClipSource, FrameRate, Group, MediaId, MediaInfo, MediaItem, Project, Timeline,
    VideoStreamInfo,
    cursor::{CursorImage, CursorRecord, CursorWriter},
    cursor_edit::CursorReplacement,
};
use std::time::{Duration, Instant};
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
fn command(clip: ClipId, media: U64) -> Command {
    Command::CursorImageFromMedia {
        clip: U64(clip.0),
        media,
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
fn refuse(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
    code: Code,
) {
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        f.app.doc.editor.path().to_vec(),
    );
    assert_eq!(
        exchange(f, send, replies, req).result.unwrap_err().code,
        code
    );
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(f), h);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
}
fn result(reply: &Reply, clip: ClipId, expected: bool) -> DocumentRef {
    let Outcome::ClipCursorImageSet {
        document,
        clip: actual,
        changed,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("cursor image result")
    };
    assert_eq!(*actual, U64(clip.0));
    assert_eq!(*changed, expected);
    document.clone()
}
fn bmp() -> Vec<u8> {
    let mut bytes = vec![0_u8; 54];
    bytes[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 102_u32), (10, 54), (14, 40), (18, 4), (22, 4), (34, 48)] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
    for _ in 0..16 {
        bytes.extend_from_slice(&[0, 255, 0]);
    }
    bytes
}
fn generate(source: &std::path::Path, sidecar: &std::path::Path) -> MediaInfo {
    let settings = ct_media::VideoSettings {
        encoder: "ffv1".into(),
        width: 64,
        height: 64,
        frame_rate: FrameRate::FPS_30,
        rate: ct_media::RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let mut writer = ct_media::MediaWriter::create(source, Some(&settings), None, &[]).unwrap();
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
fn pixels(project: &Project, green: bool) {
    let rgba =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 64], None).unwrap();
    let color = if green {
        [0, 255, 0, 255]
    } else {
        [255, 0, 0, 255]
    };
    let at = (33 * 64 + 33) * 4;
    assert!(
        rgba[at..at + 4]
            .iter()
            .zip(color)
            .all(|(a, b)| a.abs_diff(b) <= 2),
        "owned cursor pixel: {:?}",
        &rgba[at..at + 4]
    );
    assert_eq!(
        &rgba[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &[0, 0, 0, 255]
    );
}
#[test]
fn actual_mcp_approved_cursor_image_pixels_guards_noop_retry_atomic_undo_original_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("generated-screen.mkv");
    let sidecar = f.path("generated-screen.ctcursor");
    let green = f.path("approved-green.bmp");
    let bare = f.path("unapproved-green.bmp");
    let info = generate(&source, &sidecar);
    let video = info.video[0].index;
    let image_bytes = bmp();
    std::fs::write(&green, &image_bytes).unwrap();
    std::fs::write(&bare, &image_bytes).unwrap();
    let source_bytes = std::fs::read(&source).unwrap();
    let sidecar_bytes = std::fs::read(&sidecar).unwrap();
    let source_modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let sidecar_modified = std::fs::metadata(&sidecar).unwrap().modified().unwrap();
    let green_modified = std::fs::metadata(&green).unwrap().modified().unwrap();
    let id = f.clip;
    let owner = f.app.doc.editor.owner();
    let mut partner = None;
    let mut group = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 64];
        project.settings.background = [0, 0, 0, 255];
        project.media.push(MediaItem {
            id: MediaId(901),
            path: source.clone(),
            name: "Generated recorded screen".into(),
            cursor: Some(sidecar.clone()),
            info,
            provenance: None,
        });
        let target = &mut project.timeline.tracks[0].clips[0];
        target.source = ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(video),
            audio_stream: None,
        };
        target.source_len = Some(Time::from_millis(2000));
        target.cursor.smoothing = -0.0;
        target.audio.volume.set_at(Time(17), 0.25, true);
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(0, project.timeline.tracks[0].clips[0].clone())
            .unwrap();
        project.timeline.add_track(1);
        let other = project
            .timeline
            .insert_clip(1, project.timeline.tracks[0].clips[0].clone())
            .unwrap();
        project.timeline.link_clips(&[id, other]).unwrap();
        project.timeline.tracks[1].hidden = true;
        project.timeline.tracks[1].locked = true;
        partner = Some(other);
        project.timeline.add_track(2);
        group = Some(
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
        project.timeline.tracks[2].hidden = true;
        project.media.push(MediaItem {
            id: MediaId(5000),
            path: bare.clone(),
            name: "Loaded metadata only".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::ZERO,
                container: "declared".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: 4,
                    height: 4,
                    frame_rate: None,
                    codec: "bmp".into(),
                    pixel_format: "bgr24".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: 102,
                is_still_image: true,
            },
            provenance: None,
        });
        project.timeline.add_marker(Time(23), "Retained marker");
    });
    let partner = partner.unwrap();
    let group = group.unwrap();
    f.app.set_selection(vec![id, partner]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.player.seek(f.app.state.playhead);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    pixels(f.app.root_project(), false);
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
    let missing = next(&mut sequence, None, command(id, U64(5000)));
    refuse(&mut f, &send, &replies, &missing, Code::StaleDocument);
    let forged = next(
        &mut sequence,
        Some(&initial.document),
        command(id, U64(5000)),
    );
    refuse(&mut f, &send, &replies, &forged, Code::NotFound);
    crate::automation::choose_media(&mut f.app, vec![green.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("existing explicit approval")
    };
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::MediaImport { grant },
    );
    let Outcome::Import { job, .. } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("owned native import")
    };
    let start = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("import result")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let imported = f.app.root_project().clone();
    let path = imported
        .media
        .iter()
        .find(|item| item.id.0 == media.0)
        .unwrap()
        .path
        .clone();
    let change = next(&mut sequence, Some(&read.document), command(id, media));
    let receipt = exchange(&mut f, &send, &replies, &change);
    let document = result(&receipt, id, true);
    let mut expected = imported.clone();
    expected.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: path.clone(),
        hotspot: [0.0, 0.0],
    });
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.owner(), owner);
    pixels(f.app.root_project(), true);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    let h = history(&f);
    let equal = next(&mut sequence, Some(&document), command(id, media));
    result(&exchange(&mut f, &send, &replies, &equal), id, false);
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
            path: path.clone(),
            hotspot: [-0.0, -0.0],
        });
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let raw = read
        .clips
        .iter()
        .find(|clip| clip.id == U64(id.0))
        .unwrap()
        .cursor_replacement
        .as_ref()
        .unwrap();
    assert_eq!(
        serde_json::to_value(raw).unwrap(),
        json!({"kind":"custom","hotspot":["-0","-0"]})
    );
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let equal = next(&mut sequence, Some(&read.document), command(id, media));
    result(&exchange(&mut f, &send, &replies, &equal), id, false);
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    let Some(CursorReplacement::Custom { hotspot, .. }) = &f.app.root_project().timeline.tracks[0]
        .clips[0]
        .cursor
        .replacement
    else {
        panic!("custom")
    };
    assert!(
        hotspot
            .iter()
            .all(|value| value.to_bits() == (-0.0_f32).to_bits())
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
            path: path.clone(),
            hotspot: [0.0, 0.0],
        });
        project.timeline.tracks[0].clips[0].audio.volume.value = 1.0;
    });
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &equal, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    let undo_id = f.app.doc.editor.undo_id();
    assert!(undo_id.is_some());
    f.app.reopen_live_edit(undo_id, "Human cursor typing");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    f.app.state.pending = None;
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    f.app.state.project_format.draft = None;
    let image = f
        .app
        .root_project()
        .media
        .iter()
        .find(|item| item.id.0 == media.0)
        .unwrap()
        .clone();
    for duplicate in [false, true] {
        f.app.doc.editor.apply_root_untracked(|project| {
            if duplicate {
                project.media.push(image.clone());
            } else {
                project
                    .media
                    .iter_mut()
                    .find(|item| item.id == image.id)
                    .unwrap()
                    .info
                    .file_size += 1;
            }
        });
        let read = inspect(&mut f, &send, &replies, &mut sequence);
        let equal = next(&mut sequence, Some(&read.document), command(id, media));
        refuse(&mut f, &send, &replies, &equal, Code::NotFound);
        f.app.doc.editor.apply_root_untracked(|project| {
            if duplicate {
                project.media.pop();
            } else {
                *project
                    .media
                    .iter_mut()
                    .find(|item| item.id == image.id)
                    .unwrap() = image.clone();
            }
        });
    }
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
            path: path.clone(),
            hotspot: [0.25, 0.0],
        });
        let mut bad = Clip::new(
            Time::ZERO,
            Time::ZERO,
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        bad.id = ClipId(99999);
        project.timeline.tracks[1].clips.push(bad);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let rollback = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &rollback, Code::InvalidEdit);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[1]
            .clips
            .retain(|clip| clip.id != ClipId(99999));
        project.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
            path: path.clone(),
            hotspot: [0.0, 0.0],
        });
    });
    assert_eq!(f.app.root_project(), &expected);
    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.set_selection(vec![id]);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let locked = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &locked, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = false);
    assert!(f.app.doc.editor.focus(vec![]));
    f.app.set_selection(vec![id, partner]);
    assert_eq!(f.app.root_project(), &expected);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let saved = f.path("custom-cursor.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    pixels(reopened.root_project(), true);
    let undo = next(&mut sequence, Some(&read.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one image Undo")
    };
    assert_eq!(f.app.root_project(), &imported);
    pixels(f.app.root_project(), false);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &imported);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let expired = next(&mut sequence, Some(&read.document), command(id, media));
    refuse(&mut f, &send, &replies, &expired, Code::NotFound);
    let clear = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipCursorReplacement { clip: U64(id.0) }],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &clear).result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &imported);
    pixels(f.app.root_project(), false);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(
        read.clips
            .iter()
            .find(|clip| clip.id == U64(id.0))
            .unwrap()
            .cursor_replacement,
        Some(ClipCursorReplacement::None {})
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(std::fs::read(&sidecar).unwrap(), sidecar_bytes);
    assert_eq!(std::fs::read(&green).unwrap(), image_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        source_modified
    );
    assert_eq!(
        std::fs::metadata(&sidecar).unwrap().modified().unwrap(),
        sidecar_modified
    );
    assert_eq!(
        std::fs::metadata(&green).unwrap().modified().unwrap(),
        green_modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
