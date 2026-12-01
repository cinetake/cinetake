//! One generated approval/import/catalogue/place route over real MCP and pipe.
use super::*;
use crate::automation::protocol::{DocumentRef, I64, Inspection};
use ct_model::{Clip, ClipId, ClipSource, Group, MediaId, Timeline};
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
fn next(sequence: &mut u64, doc: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = doc.cloned();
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
        panic!("bootstrap reference expected")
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
    let project = f.app.root_project().clone();
    let h = history(f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    assert_eq!(
        exchange(f, send, replies, req).result.unwrap_err().code,
        code
    );
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), h);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
}
fn place(media: U64, track: U64, at: Time) -> Command {
    Command::PlaceMedia {
        media,
        track,
        at: I64(at.ticks()),
    }
}
fn bmp(path: &std::path::Path) {
    let mut data = vec![0_u8; 70];
    data[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 70_u32), (10, 54), (14, 40), (18, 2), (22, 2), (34, 16)] {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[26..28].copy_from_slice(&1_u16.to_le_bytes());
    data[28..30].copy_from_slice(&24_u16.to_le_bytes());
    data[54..].fill(100);
    std::fs::write(path, data).unwrap();
}

#[test]
fn actual_mcp_granted_media_catalogue_placement_refusals_retry_undo_reopen_and_frame() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let original_clip = f.clip;
    let source = f.path("approved-picture.bmp");
    let bare_source = f.path("saved-unapproved-picture.bmp");
    bmp(&source);
    bmp(&bare_source);
    let source_bytes = std::fs::read(&source).unwrap();
    let bare_bytes = std::fs::read(&bare_source).unwrap();
    let source_modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let bare_id = MediaId(5000);
    let mut group = None;
    // Exact generated setup; its bare saved item is deliberately not an import
    // approval and is never treated as proof that the service probed that file.
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [32, 32];
        project.timeline.add_track(1);
        project.timeline.tracks[1].locked = true;
        project.timeline.add_track(2);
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
        project.media.push(ct_model::MediaItem {
            id: bare_id,
            path: bare_source.clone(),
            name: "Saved, never approved".into(),
            cursor: None,
            info: ct_model::MediaInfo {
                duration: Time::ZERO,
                container: "declared generated bmp fixture".into(),
                file_size: 70,
                is_still_image: true,
                audio: Vec::new(),
                video: vec![ct_model::media::VideoStreamInfo {
                    index: 0,
                    width: 2,
                    height: 2,
                    frame_rate: None,
                    codec: "bmp".into(),
                    pixel_format: "bgr24".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
            },
            provenance: None,
        });
    });
    let group = group.unwrap();
    let track = U64(f.app.project().timeline.tracks[0].id.0);
    let locked_track = U64(f.app.project().timeline.tracks[1].id.0);
    f.app.set_selection(vec![original_clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let initial = f.app.root_project().clone();
    let initial_history = history(&f);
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
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"];
    assert!(
        schema["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("place_media"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "place_media")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["command", "media", "track", "at"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    let mut sequence = 1;
    let bootstrap = inspect(&mut f, &send, &replies, &mut sequence);
    let start = Time::from_millis(2000) + Time(7);
    let no_grant = next(
        &mut sequence,
        Some(&bootstrap.document),
        place(U64(bare_id.0), track, start),
    );
    refuse(&mut f, &send, &replies, &no_grant, Code::NotFound);
    let malformed = next(
        &mut sequence,
        Some(&bootstrap.document),
        place(U64(bare_id.0), track, start),
    );
    sequence -= 1; // malformed MCP arguments never reach the sequence ledger.
    let mut malformed = call(101, &malformed);
    malformed["params"]["arguments"]["command"]["path"] = json!("unavailable.bmp");
    send.send(lines(&[malformed])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.root_project(), &initial);
    assert_eq!(history(&f), initial_history);
    // Actual existing UI approval handlers, called programmatically; no native
    // picker, implicit sidecar discovery or inherited resource approval is used.
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let grants = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("explicit media grant expected")
    };
    let import = next(
        &mut sequence,
        Some(&bootstrap.document),
        Command::MediaImport { grant },
    );
    let imported_job = exchange(&mut f, &send, &replies, &import);
    let Outcome::Import { job, .. } = imported_job.result.as_ref().unwrap() else {
        panic!("owned import expected")
    };
    let job = *job;
    assert_eq!(exchange(&mut f, &send, &replies, &import), imported_job);
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "generated import must retire"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let current = inspect(&mut f, &send, &replies, &mut sequence);
    let status = next(
        &mut sequence,
        Some(&current.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } =
        exchange(&mut f, &send, &replies, &status).result.unwrap()
    else {
        panic!("retained import status expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let catalogue = next(
        &mut sequence,
        Some(&current.document),
        Command::InspectMedia {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::MediaInspection {
        inspection: catalogue,
    } = exchange(&mut f, &send, &replies, &catalogue)
        .result
        .unwrap()
    else {
        panic!("curated catalogue expected")
    };
    assert_eq!(catalogue.media_count, U64(2));
    assert!(
        !catalogue
            .media
            .iter()
            .find(|row| row.id == U64(bare_id.0))
            .unwrap()
            .current_import
    );
    let row = catalogue.media.iter().find(|row| row.id == media).unwrap();
    assert!(row.ready && row.current_import && row.is_still_image);
    let video = row.first_video.as_ref().unwrap();
    assert_eq!(
        (video.index, video.width, video.height),
        (U64(0), U64(2), U64(2))
    );
    let document = catalogue.document;
    let imported = f.app.root_project().clone();
    let imported_history = history(&f);
    for (command, code) in [
        (place(U64(bare_id.0), track, start), Code::NotFound),
        (place(media, locked_track, start), Code::Locked),
        (place(media, track, Time::ZERO), Code::InvalidEdit),
        (place(media, track, Time(-1)), Code::InvalidEdit),
        (place(media, track, Time(i64::MAX)), Code::InvalidEdit),
    ] {
        let req = next(&mut sequence, Some(&document), command);
        refuse(&mut f, &send, &replies, &req, code);
    }
    f.app
        .reopen_live_edit(imported_history.1, "Unrelated human input stays owned");
    let live = next(&mut sequence, Some(&document), place(media, track, start));
    refuse(&mut f, &send, &replies, &live, Code::Busy);
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    assert_eq!(history(&f), imported_history);
    assert!(f.app.doc.editor.focus(vec![group]));
    let child = inspect(&mut f, &send, &replies, &mut sequence);
    let nested = next(
        &mut sequence,
        Some(&child.document),
        place(media, track, start),
    );
    refuse(&mut f, &send, &replies, &nested, Code::InvalidEdit);
    assert!(f.app.doc.editor.focus(Vec::new()));
    let root = inspect(&mut f, &send, &replies, &mut sequence);
    let stale = next(&mut sequence, Some(&document), place(media, track, start));
    refuse(&mut f, &send, &replies, &stale, Code::StaleDocument);
    assert_eq!(f.app.root_project(), &imported);
    let before_undo = f.app.doc.editor.undo_id();
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let placement = next(
        &mut sequence,
        Some(&root.document),
        place(media, track, start),
    );
    let placed = exchange(&mut f, &send, &replies, &placement);
    let Outcome::MediaPlaced {
        document,
        media: got_media,
        track: got_track,
        clip,
        start: got_start,
        duration,
    } = placed.result.as_ref().unwrap()
    else {
        panic!("one placement expected")
    };
    assert_eq!(
        (*got_media, *got_track, *got_start, *duration),
        (
            media,
            track,
            I64(start.ticks()),
            I64(Time::from_millis(5000).ticks())
        )
    );
    let document = document.clone();
    let clip = ClipId(clip.0);
    let item = imported
        .media
        .iter()
        .find(|item| item.id == MediaId(media.0))
        .unwrap();
    let mut expected = imported.clone();
    let expected_clip = expected
        .timeline
        .insert_clip(0, crate::EditorApp::clip_for_media(item, start))
        .unwrap();
    assert_eq!(clip, expected_clip);
    assert_eq!(f.app.root_project(), &expected);
    let saved_clip = expected.timeline.clip(clip).unwrap();
    assert_eq!(
        saved_clip.source,
        ClipSource::Media {
            media: MediaId(media.0),
            video_stream: Some(0),
            audio_stream: None
        }
    );
    assert_eq!(saved_clip.source_in, Time::ZERO);
    assert_eq!(saved_clip.speed.ppm(), 1_000_000);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let after_place = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &placement), placed);
    assert_eq!(history(&f), after_place);
    let duplicate_span = next(&mut sequence, Some(&document), place(media, track, start));
    refuse(&mut f, &send, &replies, &duplicate_span, Code::InvalidEdit);
    let fresh = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(fresh.document, document);
    assert!(fresh.clips.iter().any(|row| row.id == U64(clip.0)
        && row.start == I64(start.ticks())
        && row.duration == *duration));
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one placement Undo expected")
    };
    assert_eq!(f.app.root_project(), &imported);
    assert_eq!(f.app.doc.editor.undo_id(), before_undo);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("granted-picture-placed.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    // One real original-media frame of the generated uniform gray BMP, after the
    // old Color/Group clips end. This is neither a picker nor a capture test.
    let gpu =
        ct_render::headless_device().expect("GPU or software adapter for placed-picture frame");
    let frame = ct_engine::export::render_frame(
        f.app.root_project(),
        start + Time::from_millis(500),
        [32, 32],
        Some(&gpu),
    )
    .unwrap();
    assert_eq!(frame.len(), 32 * 32 * 4);
    let pixel = &frame[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 4];
    assert_eq!(pixel[3], 255);
    for component in &pixel[..3] {
        assert!(
            (99..=101).contains(component),
            "gray100 interior: {pixel:?}"
        );
    }
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(std::fs::read(&bare_source).unwrap(), bare_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        source_modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
