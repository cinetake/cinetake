//! Actual existing approval/native-import route, then opaque-ID watermark binding.
use super::*;
use crate::automation::input_grants::ordinary_spelling;
use crate::automation::protocol::{DocumentRef, Edit, Inspection, WatermarkAnchor};
use ct_model::{
    Clip, ClipSource, Group, MediaId, MediaInfo, MediaItem, Timeline, VideoStreamInfo,
    project::Watermark,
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
fn bmp(bgr: [u8; 3]) -> Vec<u8> {
    let mut bytes = vec![0_u8; 54];
    bytes[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 102_u32), (10, 54), (14, 40), (18, 4), (22, 4), (34, 48)] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
    for _ in 0..16 {
        bytes.extend_from_slice(&bgr);
    }
    bytes
}
fn pixels(project: &ct_model::Project, probes: &[(usize, usize, [u8; 4])]) {
    let frame = ct_engine::export::render_frame(project, Time::ZERO, [100, 80], None).unwrap();
    for &(x, y, rgba) in probes {
        let at = (y * 100 + x) * 4;
        assert!(
            frame[at..at + 4]
                .iter()
                .zip(rgba)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "watermark pixel ({x},{y}): {:?}",
            &frame[at..at + 4]
        );
    }
}
#[test]
fn actual_mcp_approved_import_creates_replaces_watermark_pixels_authority_refusals_retry_undo_reopen()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let red = f.path("approved-red.bmp");
    let blue = f.path("approved-blue.bmp");
    let bare = f.path("unapproved-bare.bmp");
    let red_bytes = bmp([0, 0, 255]);
    let blue_bytes = bmp([255, 0, 0]);
    std::fs::write(&red, &red_bytes).unwrap();
    std::fs::write(&blue, &blue_bytes).unwrap();
    std::fs::write(&bare, &red_bytes).unwrap();
    let red_modified = std::fs::metadata(&red).unwrap().modified().unwrap();
    let blue_modified = std::fs::metadata(&blue).unwrap().modified().unwrap();
    let mut group = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [100, 80];
        project.settings.background = [0, 0, 0, 255];
        project.settings.watermark = None;
        project.timeline.tracks[0].clips[0].source = ClipSource::Color([0, 0, 0, 255]);
        project.timeline.add_track(1);
        project.timeline.add_track(2);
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
            name: "Saved metadata, never approved".into(),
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
    let forged = next(
        &mut sequence,
        Some(&initial.document),
        Command::WatermarkFromMedia { media: U64(5000) },
    );
    refuse(&mut f, &send, &replies, &forged, Code::NotFound);
    crate::automation::choose_media(&mut f.app, vec![red.clone(), blue.clone()]);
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
    let red_id = items[0].media.unwrap();
    let blue_id = items[1].media.unwrap();
    let imported = f.app.root_project().clone();
    let imported_red = imported
        .media
        .iter()
        .find(|item| item.id.0 == red_id.0)
        .unwrap()
        .path
        .clone();
    let imported_blue = imported
        .media
        .iter()
        .find(|item| item.id.0 == blue_id.0)
        .unwrap()
        .path
        .clone();
    assert_eq!(
        imported_red,
        ordinary_spelling(&std::fs::canonicalize(&red).unwrap())
    );
    assert_eq!(
        imported_blue,
        ordinary_spelling(&std::fs::canonicalize(&blue).unwrap())
    );
    let create = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    let create_receipt = exchange(&mut f, &send, &replies, &create);
    let Outcome::WatermarkSet {
        document,
        changed: true,
    } = create_receipt.result.as_ref().unwrap()
    else {
        panic!("create watermark")
    };
    let document = document.clone();
    let mut red_project = imported.clone();
    red_project.settings.watermark = Some(Watermark {
        path: imported_red,
        ..Watermark::default()
    });
    assert_eq!(f.app.root_project(), &red_project);
    pixels(
        f.app.root_project(),
        &[(60, 40, [179, 0, 0, 255]), (5, 5, [0, 0, 0, 255])],
    );
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&document),
        Command::WatermarkFromMedia { media: red_id },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &equal).result,
        Ok(Outcome::WatermarkSet { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &equal).result,
        Ok(Outcome::WatermarkSet { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].clips[0].audio.volume.value = 1.0);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let style = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![
                Edit::SetWatermarkEnabled { enabled: false },
                Edit::SetWatermarkAnchor {
                    watermark_anchor: WatermarkAnchor::TopLeft,
                },
                Edit::SetWatermarkStyle {
                    size_ppm: U64(200000),
                    opacity_ppm: U64(500000),
                    margin_millipixels: U64(4000),
                },
            ],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &style).result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let styled_red = f.app.root_project().clone();
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Locked);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = false);
    let id = f.app.doc.editor.undo_id();
    assert!(id.is_some());
    f.app.reopen_live_edit(id, "Human watermark image typing");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    f.app.state.pending = None;
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    refuse(&mut f, &send, &replies, &equal, Code::Busy);
    assert_eq!(f.app.state.project_format.draft, Some(draft));
    f.app.state.project_format.draft = None;
    assert!(f.app.doc.editor.focus(vec![group]));
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: red_id },
    );
    refuse(&mut f, &send, &replies, &equal, Code::InvalidEdit);
    assert!(f.app.doc.editor.focus(vec![]));
    let blue_source = f
        .app
        .root_project()
        .media
        .iter()
        .find(|item| item.id.0 == blue_id.0)
        .unwrap()
        .clone();
    for duplicate in [false, true] {
        f.app.doc.editor.apply_root_untracked(|project| {
            if duplicate {
                project.media.push(blue_source.clone());
            } else {
                project
                    .media
                    .iter_mut()
                    .find(|item| item.id == blue_source.id)
                    .unwrap()
                    .info
                    .file_size += 1;
            }
        });
        let read = inspect(&mut f, &send, &replies, &mut sequence);
        let req = next(
            &mut sequence,
            Some(&read.document),
            Command::WatermarkFromMedia { media: blue_id },
        );
        refuse(&mut f, &send, &replies, &req, Code::NotFound);
        f.app.doc.editor.apply_root_untracked(|project| {
            if duplicate {
                project.media.pop();
            } else {
                *project
                    .media
                    .iter_mut()
                    .find(|item| item.id == blue_source.id)
                    .unwrap() = blue_source.clone();
            }
        });
    }
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].clips[0].duration = Time::ZERO);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: blue_id },
    );
    refuse(&mut f, &send, &replies, &req, Code::InvalidEdit);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].duration = Time::from_millis(2000)
    });
    assert_eq!(f.app.root_project(), &styled_red);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let replace = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: blue_id },
    );
    let receipt = exchange(&mut f, &send, &replies, &replace);
    let Outcome::WatermarkSet {
        document,
        changed: true,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("replace approved image")
    };
    let document = document.clone();
    let mut expected = styled_red.clone();
    expected.settings.watermark.as_mut().unwrap().path = imported_blue;
    assert_eq!(f.app.root_project(), &expected);
    assert!(!expected.settings.watermark.as_ref().unwrap().enabled);
    pixels(f.app.root_project(), &[(5, 5, [0, 0, 0, 255])]);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&document),
        Command::WatermarkFromMedia { media: blue_id },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &equal).result,
        Ok(Outcome::WatermarkSet { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(exchange(&mut f, &send, &replies, &replace), receipt);
    let stale = next(
        &mut sequence,
        Some(&read.document),
        Command::WatermarkFromMedia { media: blue_id },
    );
    refuse(&mut f, &send, &replies, &stale, Code::StaleDocument);
    let saved = f.path("approved-watermark.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one replacement Undo")
    };
    assert_eq!(f.app.root_project(), &styled_red);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &replace), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &styled_red);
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
        Command::WatermarkFromMedia { media: blue_id },
    );
    refuse(&mut f, &send, &replies, &expired, Code::NotFound);
    let enable = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![Edit::SetWatermarkEnabled { enabled: true }],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &enable).result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    pixels(
        f.app.root_project(),
        &[
            (5, 5, [0, 0, 128, 255]),
            (20, 20, [0, 0, 128, 255]),
            (70, 60, [0, 0, 0, 255]),
        ],
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&red).unwrap(), red_bytes);
    assert_eq!(std::fs::read(&blue).unwrap(), blue_bytes);
    assert_eq!(
        std::fs::metadata(&red).unwrap().modified().unwrap(),
        red_modified
    );
    assert_eq!(
        std::fs::metadata(&blue).unwrap().modified().unwrap(),
        blue_modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
