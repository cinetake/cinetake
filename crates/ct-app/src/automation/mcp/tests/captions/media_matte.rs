//! Actual authenticated MCP through existing UI approval and owned native import.
use super::*;
use crate::automation::protocol::{ClipMatteMode, DocumentRef, Inspection};
use ct_model::{
    Clip, ClipSource, FrameRate, Group, MediaId, MediaInfo, MediaItem, Speed, Timeline,
    VideoStreamInfo,
    matte::{Matte, MatteSource},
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
fn command(clip: ct_model::ClipId, media: U64, matte_mode: ClipMatteMode) -> Command {
    Command::MatteFromMedia {
        clip: U64(clip.0),
        media,
        matte_mode,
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
    let before = f.app.root_project().clone();
    let h = history(f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.doc.editor.path().to_vec(),
    );
    assert_eq!(
        exchange(f, send, replies, req).result.unwrap_err().code,
        code
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(f), h);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
}
fn bmp() -> Vec<u8> {
    let mut bytes = vec![0_u8; 54];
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
    for y in 0..16 {
        for x in 0..16 {
            let v = if (4..12).contains(&x) && (4..12).contains(&y) {
                255
            } else {
                0
            };
            bytes.extend_from_slice(&[v, v, v]);
        }
    }
    bytes
}
fn pixels(project: &ct_model::Project, millis: i64, center: [u8; 4], outside: [u8; 4]) {
    let frame = ct_engine::export::render_frame(project, Time::from_millis(millis), [16, 16], None)
        .unwrap();
    for (x, y, rgba) in [(8, 8, center), (1, 1, outside)] {
        let at = (y * 16 + x) * 4;
        assert!(
            frame[at..at + 4]
                .iter()
                .zip(rgba)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "media matte pixel ({x},{y}) at {millis}: {:?}",
            &frame[at..at + 4]
        );
    }
}
#[test]
fn actual_mcp_approved_image_video_mattes_modes_receiving_trim_speed_authority_undo_retry_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let image = f.path("approved-mask.bmp");
    let video = f.path("approved-mask.mkv");
    let bare = f.path("unapproved-mask.bmp");
    let image_bytes = bmp();
    std::fs::write(&image, &image_bytes).unwrap();
    std::fs::write(&bare, &image_bytes).unwrap();
    // Owned generated video only. This source fixture is authored, never run by the handoff agent.
    let video_settings = ct_media::VideoSettings {
        encoder: "ffv1".into(),
        width: 16,
        height: 16,
        frame_rate: FrameRate::new(2, 1),
        rate: ct_media::RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer =
        ct_media::MediaWriter::create(&video, Some(&video_settings), None, &[]).unwrap();
    for value in [0, 0, 255, 255] {
        let rgba: Vec<u8> = (0..256).flat_map(|_| [value, value, value, 255]).collect();
        writer.write_video(&rgba, 16, 16).unwrap();
    }
    writer.finish().unwrap();
    let video_bytes = std::fs::read(&video).unwrap();
    let image_modified = std::fs::metadata(&image).unwrap().modified().unwrap();
    let video_modified = std::fs::metadata(&video).unwrap().modified().unwrap();
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [16, 16];
        project.settings.background = [0, 0, 255, 255];
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([255, 0, 0, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let receiver = &mut project.timeline.tracks[0].clips[0];
        receiver.source = ClipSource::Group(Box::new(Group::new(child)));
        receiver.start = Time::from_millis(100);
        receiver.duration = Time::from_millis(500);
        receiver.source_in = Time::from_millis(250);
        receiver.source_len = Some(Time::from_millis(2000));
        receiver.speed = Speed::from_ppm(2_000_000);
        project.timeline.add_track(1);
        project.timeline.tracks[1].locked = true;
        project.timeline.tracks[1].hidden = true;
        project.timeline.captions.add(
            Time::from_millis(700),
            Time::from_millis(900),
            "Retained caption".into(),
        );
        project.media.push(MediaItem {
            id: MediaId(5000),
            path: bare.clone(),
            name: "Saved metadata, never approved".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::ZERO,
                container: "declared".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: 16,
                    height: 16,
                    frame_rate: None,
                    codec: "bmp".into(),
                    pixel_format: "bgr24".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: 822,
                is_still_image: true,
            },
            provenance: None,
        });
    });
    f.app.root_project().timeline.validate().unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(300);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(550)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let clip = f.clip;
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
    let missing = next(
        &mut sequence,
        None,
        command(clip, U64(5000), ClipMatteMode::Alpha),
    );
    refuse(&mut f, &send, &replies, &missing, Code::StaleDocument);
    let forged = next(
        &mut sequence,
        Some(&initial.document),
        command(clip, U64(5000), ClipMatteMode::Alpha),
    );
    refuse(&mut f, &send, &replies, &forged, Code::NotFound);
    crate::automation::choose_media(&mut f.app, vec![image.clone(), video.clone()]);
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
        panic!("actual owned import")
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < Duration::from_secs(10));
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
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|item| item.error.is_none()));
    let image_id = items[0].media.unwrap();
    let video_id = items[1].media.unwrap();
    let imported = f.app.root_project().clone();
    let red = [255, 0, 0, 255];
    let blue = [0, 0, 255, 255];
    for (mode, center, outside) in [
        (ClipMatteMode::Alpha, red, red),
        (ClipMatteMode::AlphaInverted, blue, blue),
        (ClipMatteMode::LumaInverted, blue, red),
        (ClipMatteMode::Luma, red, blue),
    ] {
        let read = inspect(&mut f, &send, &replies, &mut sequence);
        let req = next(
            &mut sequence,
            Some(&read.document),
            command(clip, image_id, mode),
        );
        assert!(matches!(
            exchange(&mut f, &send, &replies, &req).result,
            Ok(Outcome::ClipMatteSet { changed: true, .. })
        ));
        let mut expected = imported.clone();
        expected.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
            source: MatteSource::Media(MediaId(image_id.0)),
            mode: mode.into(),
        });
        assert_eq!(f.app.root_project(), &expected);
        pixels(f.app.root_project(), 200, center, outside);
    }
    let image_project = f.app.root_project().clone();
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &equal).result,
        Ok(Outcome::ClipMatteSet { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &equal).result,
        Ok(Outcome::ClipMatteSet { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = 1.0
    });
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &equal, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    let id = f.app.doc.editor.undo_id();
    assert!(id.is_some());
    f.app.reopen_live_edit(id, "Human matte typing");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    f.app.state.pending = None;
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    assert_eq!(f.app.state.project_format.draft, Some(draft));
    f.app.state.project_format.draft = None;
    assert!(f.app.doc.editor.focus(vec![clip]));
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        command(clip, image_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &equal, Code::InvalidEdit);
    assert!(f.app.doc.editor.focus(vec![]));
    let video_source = f
        .app
        .root_project()
        .media
        .iter()
        .find(|item| item.id.0 == video_id.0)
        .unwrap()
        .clone();
    for duplicate in [false, true] {
        f.app.doc.editor.apply_root_untracked(|project| {
            if duplicate {
                project.media.push(video_source.clone());
            } else {
                project
                    .media
                    .iter_mut()
                    .find(|item| item.id == video_source.id)
                    .unwrap()
                    .info
                    .file_size += 1;
            }
        });
        let read = inspect(&mut f, &send, &replies, &mut sequence);
        let req = next(
            &mut sequence,
            Some(&read.document),
            command(clip, video_id, ClipMatteMode::Luma),
        );
        refuse(&mut f, &send, &replies, &req, Code::NotFound);
        f.app.doc.editor.apply_root_untracked(|project| {
            if duplicate {
                project.media.pop();
            } else {
                *project
                    .media
                    .iter_mut()
                    .find(|item| item.id == video_source.id)
                    .unwrap() = video_source.clone();
            }
        });
    }
    // A valid receiver/source passes admission; ordinary merged-root validation rolls back the candidate matte.
    f.app.doc.editor.apply_root_untracked(|project| {
        let mut bad = Clip::new(
            Time::ZERO,
            Time::ZERO,
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        bad.id = ct_model::ClipId(9999);
        project.timeline.tracks[1].clips.push(bad);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        command(clip, video_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &req, Code::InvalidEdit);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].clips.clear());
    assert_eq!(f.app.root_project(), &image_project);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let replace = next(
        &mut sequence,
        Some(&read.document),
        command(clip, video_id, ClipMatteMode::Luma),
    );
    let receipt = exchange(&mut f, &send, &replies, &replace);
    let Outcome::ClipMatteSet {
        document,
        clip: returned,
        changed: true,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("replace approved media matte")
    };
    assert_eq!(*returned, U64(clip.0));
    let document = document.clone();
    let mut expected = image_project.clone();
    expected.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(video_id.0)),
        mode: ClipMatteMode::Luma.into(),
    });
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        expected.timeline.tracks[0].clips[0].source_time(Time::from_millis(500)),
        Time::from_millis(1050)
    );
    for (millis, color) in [(110, blue), (500, red), (200, blue)] {
        pixels(f.app.root_project(), millis, color, color);
    }
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&document),
        command(clip, video_id, ClipMatteMode::Luma),
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &equal).result,
        Ok(Outcome::ClipMatteSet { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(exchange(&mut f, &send, &replies, &replace), receipt);
    let stale = next(
        &mut sequence,
        Some(&read.document),
        command(clip, video_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &stale, Code::StaleDocument);
    let saved = f.path("approved-media-matte.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    pixels(reopened.root_project(), 110, blue, blue);
    pixels(reopened.root_project(), 500, red, red);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one media-matte Undo")
    };
    assert_eq!(f.app.root_project(), &image_project);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &replace), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &image_project);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let expired = next(
        &mut sequence,
        Some(&read.document),
        command(clip, video_id, ClipMatteMode::Luma),
    );
    refuse(&mut f, &send, &replies, &expired, Code::NotFound);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&image).unwrap(), image_bytes);
    assert_eq!(std::fs::read(&video).unwrap(), video_bytes);
    assert_eq!(
        std::fs::metadata(&image).unwrap().modified().unwrap(),
        image_modified
    );
    assert_eq!(
        std::fs::metadata(&video).unwrap().modified().unwrap(),
        video_modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
