//! Actual declared cursor slots; the declared sidecar deliberately remains absent.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem,
    cursor_effects::{CursorHighlight, CursorSpotlight},
    media::VideoStreamInfo,
};
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut r = request(*sequence);
    *sequence += 1;
    r.document = document.cloned();
    r.command = command;
    r
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn edited(reply: &Reply, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("decoration receipt");
    };
    assert_eq!(*actual, changed);
    document.clone()
}
#[test]
fn actual_mcp_cursor_decorations_read_set_clear_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-decorated-screen.bin");
    let sidecar = f.path("absent-decorations.ctcursor");
    let bytes = b"Metadata-only cursor decoration fixture; not renderer/decoder input.";
    std::fs::write(&source, bytes).unwrap();
    assert!(!sidecar.exists());
    let mut locked = None;
    f.app.doc.editor.apply_untracked(|p| {
        p.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared screen".into(),
            cursor: Some(sidecar.clone()),
            info: MediaInfo {
                duration: Time::from_millis(2000),
                container: "declared".into(),
                file_size: bytes.len() as u64,
                is_still_image: false,
                audio: vec![],
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "unopened".into(),
                    pixel_format: "unopened".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(ct_model::media::stream_title::SCREEN.into()),
                }],
            },
            provenance: None,
        });
        let c = &mut p.timeline.tracks[0].clips[0];
        c.source = ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        };
        c.source_len = Some(Time::from_millis(2000));
        c.cursor.smoothing = -0.0;
        c.cursor.magnify = Some(ct_model::cursor_effects::CursorMagnify::default());
        p.timeline.add_track(1);
        locked = Some(
            p.timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(1000),
                        ClipSource::Media {
                            media: MediaId(17),
                            video_stream: Some(3),
                            audio_stream: None,
                        },
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        p.timeline.tracks[1].locked = true;
    });
    let locked = locked.unwrap();
    let id = U64(f.clip.0);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time(7);
    f.app.state.timeline.range = Some((Time(1), Time(9)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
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
                |r| client.exchange(r),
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
    let inspect = req(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, &inspect).result.unwrap()
    else {
        panic!("initial raw slots");
    };
    let raw = initial
        .clips
        .iter()
        .find(|c| c.id == id)
        .unwrap()
        .cursor_decorations
        .as_ref()
        .unwrap();
    assert!(raw.highlight.is_none() && raw.spotlight.is_none());
    let h = history(&f);
    let clear = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![
            Edit::ClearClipCursorHighlight { clip: id },
            Edit::ClearClipCursorSpotlight { clip: id },
        ]),
    );
    edited(&exchange(&mut f, &send, &replies, &clear), false);
    assert_eq!(history(&f), h);
    let change = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![
            Edit::SetClipCursorHighlight {
                clip: id,
                color: [10, 20, 30, 0],
                cursor_radius_millipixels: U64(36000),
            },
            Edit::SetClipCursorSpotlight {
                clip: id,
                cursor_radius_millipixels: U64(120000),
                dim_ppm: U64(550000),
            },
        ]),
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let current = edited(&reply, true);
    assert!(
        matches!(reply.result.as_ref().unwrap(),Outcome::Edited {operations,..} if operations==&vec![EditResult::SetClipCursorHighlight {clip:id},EditResult::SetClipCursorSpotlight {clip:id}])
    );
    let mut expected = original.clone();
    let c = &mut expected.timeline.tracks[0].clips[0].cursor;
    c.highlight = Some(CursorHighlight {
        color: [10, 20, 30, 0],
        radius: 36.0,
    });
    c.spotlight = Some(CursorSpotlight {
        radius: 120.0,
        dim: 0.55,
    });
    assert_eq!(f.app.root_project(), &expected);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    let noop = req(&mut sequence, Some(&current), change.command.clone());
    edited(&exchange(&mut f, &send, &replies, &noop), false);
    assert_eq!(history(&f), h);
    let read = req(
        &mut sequence,
        Some(&current),
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(&mut f, &send, &replies, &read).result.unwrap() else {
        panic!("decoration readback");
    };
    let raw = page
        .clips
        .iter()
        .find(|c| c.id == id)
        .unwrap()
        .cursor_decorations
        .as_ref()
        .unwrap();
    assert_eq!(raw.highlight.as_ref().unwrap().color, [10, 20, 30, 0]);
    assert_eq!(
        raw.highlight
            .as_ref()
            .unwrap()
            .radius
            .as_ref()
            .unwrap()
            .as_str(),
        "36"
    );
    assert_eq!(
        raw.spotlight
            .as_ref()
            .unwrap()
            .dim
            .as_ref()
            .unwrap()
            .as_str(),
        "0.55"
    );
    let stale = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::ClearClipCursorHighlight { clip: id }]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let rollback = req(
        &mut sequence,
        Some(&current),
        batch(vec![
            Edit::ClearClipCursorHighlight { clip: id },
            Edit::ClearClipCursorSpotlight {
                clip: U64(locked.0),
            },
        ]),
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let clear = req(
        &mut sequence,
        Some(&current),
        batch(vec![
            Edit::ClearClipCursorHighlight { clip: id },
            Edit::ClearClipCursorSpotlight { clip: id },
        ]),
    );
    let cleared = edited(&exchange(&mut f, &send, &replies, &clear), true);
    assert_eq!(f.app.root_project(), &original);
    let undo = req(&mut sequence, Some(&cleared), Command::Undo {});
    let Outcome::History {
        document: undone,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one clear Undo");
    };
    assert_eq!(f.app.root_project(), &expected);
    let redo = req(&mut sequence, Some(&undone), Command::Redo {});
    let Outcome::History {
        document: redone,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("one Redo");
    };
    assert_eq!(f.app.root_project(), &original);
    let undo = req(&mut sequence, Some(&redone), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("cursor-decorations.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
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
    assert!(!sidecar.exists());
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    // Root integration: all saved cursor slots share one atomic authoring batch.
    let combined_before = f.app.root_project().clone();
    let inspect = req(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(&mut f, &send, &replies, &inspect).result.unwrap()
    else {
        panic!("combined cursor inspection");
    };
    let combined = req(
        &mut sequence,
        Some(&page.document),
        batch(vec![
            Edit::SetClipCursorHidden {
                clip: id,
                hidden: true,
            },
            Edit::SetClipCursorScale {
                clip: id,
                scale_ppm: U64(1500000),
            },
            Edit::SetClipCursorSmoothing {
                clip: id,
                smoothing_ppm: U64(250000),
            },
            Edit::SetClipCursorHighlight {
                clip: id,
                color: [11, 22, 33, 44],
                cursor_radius_millipixels: U64(40000),
            },
            Edit::SetClipCursorSpotlight {
                clip: id,
                cursor_radius_millipixels: U64(160000),
                dim_ppm: U64(600000),
            },
            Edit::SetClipCursorMagnify {
                clip: id,
                cursor_radius_millipixels: U64(85000),
                zoom_ppm: U64(2000000),
            },
            Edit::SetClipCursorClickFeedback {
                clip: id,
                click_style: crate::automation::protocol::ClipCursorClickStyle::Target,
                left_color: [50, 60, 70, 80],
                right_color: [90, 100, 110, 120],
                cursor_radius_millipixels: U64(35000),
            },
        ]),
    );
    let reply = exchange(&mut f, &send, &replies, &combined);
    let changed = edited(&reply, true);
    let mut combined_expected = combined_before.clone();
    let cursor = &mut combined_expected.timeline.tracks[0].clips[0].cursor;
    cursor.hidden = true;
    cursor.scale = 1.5;
    cursor.smoothing = 0.25;
    cursor.highlight = Some(CursorHighlight {
        color: [11, 22, 33, 44],
        radius: 40.0,
    });
    cursor.spotlight = Some(CursorSpotlight {
        radius: 160.0,
        dim: 0.6,
    });
    cursor.magnify = Some(ct_model::cursor_effects::CursorMagnify {
        radius: 85.0,
        zoom: 2.0,
    });
    cursor.clicks = Some(ct_model::cursor_effects::ClickRings {
        style: ct_model::cursor_effects::ClickStyle::Target,
        left: [50, 60, 70, 80],
        right: [90, 100, 110, 120],
        radius: 35.0,
        ..cursor.clicks.unwrap_or_default()
    });
    assert_eq!(f.app.root_project(), &combined_expected);
    let stable = history(&f);
    let equal = req(&mut sequence, Some(&changed), combined.command.clone());
    edited(&exchange(&mut f, &send, &replies, &equal), false);
    assert_eq!(history(&f), stable);
    let rollback = req(
        &mut sequence,
        Some(&changed),
        batch(vec![
            Edit::ClearClipCursorHighlight { clip: id },
            Edit::SetClipCursorMagnify {
                clip: U64(locked.0),
                cursor_radius_millipixels: U64(85000),
                zoom_ppm: U64(2000000),
            },
        ]),
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(f.app.root_project(), &combined_expected);
    assert_eq!(history(&f), stable);
    let undo = req(&mut sequence, Some(&changed), Command::Undo {});
    let Outcome::History {
        document: undone,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one combined cursor Undo");
    };
    assert_eq!(f.app.root_project(), &combined_before);
    let undone_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &combined), reply);
    assert_eq!(history(&f), undone_history);
    assert_eq!(f.app.root_project(), &combined_before);
    let redo = req(&mut sequence, Some(&undone), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &combined_expected);
    let saved = f.path("combined-cursor-authoring.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &combined_expected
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
    assert!(!sidecar.exists());
    assert_eq!(std::fs::read(&source).unwrap(), bytes);

    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
