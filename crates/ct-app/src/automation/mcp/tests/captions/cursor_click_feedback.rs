//! Actual service route using declared metadata, not renderer/decoder input.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{ClipCursorClickStyle, DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem,
    cursor_effects::{ClickRings, ClickStyle},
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
fn feedback(clip: U64, style: ClipCursorClickStyle) -> Edit {
    Edit::SetClipCursorClickFeedback {
        clip,
        click_style: style,
        left_color: [10, 20, 30, 0],
        right_color: [200, 100, 50, 255],
        cursor_radius_millipixels: U64(34000),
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
fn edited(reply: &Reply, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("click feedback receipt");
    };
    assert_eq!(*actual, changed);
    document.clone()
}
#[test]
fn actual_mcp_cursor_click_feedback_style_read_noop_retry_rollback_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-click-feedback.bin");
    let sidecar = f.path("absent-click-feedback.ctcursor");
    let bytes = b"Owned metadata-only click-feedback fixture; no decoder/render input.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    assert!(!sidecar.exists());
    let mut locked = None;
    f.app.doc.editor.apply_untracked(|p| {
        p.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared primary screen".into(),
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
        c.cursor.highlight = Some(ct_model::cursor_effects::CursorHighlight::default());
        c.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 0.25 });
        c.transform.position.set_at(Time(7), [12.0, 24.0], true);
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
        p.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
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
        panic!("initial read");
    };
    assert_eq!(
        serde_json::to_value(
            initial
                .clips
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .cursor_click_feedback
                .as_ref()
                .unwrap()
        )
        .unwrap(),
        json!({"state":"none"})
    );
    let h = history(&f);
    let absent = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::ClearClipCursorClickFeedback { clip: id }]),
    );
    edited(&exchange(&mut f, &send, &replies, &absent), false);
    assert_eq!(history(&f), h);
    let change = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![feedback(id, ClipCursorClickStyle::Target)]),
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let target = edited(&reply, true);
    assert!(
        matches!(reply.result.as_ref().unwrap(),Outcome::Edited {operations,..} if operations==&vec![EditResult::SetClipCursorClickFeedback {clip:id}])
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.clicks = Some(ClickRings {
        style: ClickStyle::Target,
        left: [10, 20, 30, 0],
        right: [200, 100, 50, 255],
        radius: 34.0,
        ..ClickRings::default()
    });
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    let read = req(
        &mut sequence,
        Some(&target),
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(&mut f, &send, &replies, &read).result.unwrap() else {
        panic!("raw feedback");
    };
    assert_eq!(
        serde_json::to_value(
            page.clips
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .cursor_click_feedback
                .as_ref()
                .unwrap()
        )
        .unwrap(),
        json!({"state":"saved","style":"target","left_color":[10,20,30,0],"right_color":[200,100,50,255],"radius":"34","duration":"0.45"})
    );
    let rings = req(
        &mut sequence,
        Some(&target),
        batch(vec![feedback(id, ClipCursorClickStyle::Rings)]),
    );
    let current = edited(&exchange(&mut f, &send, &replies, &rings), true);
    expected.timeline.tracks[0].clips[0]
        .cursor
        .clicks
        .as_mut()
        .unwrap()
        .style = ClickStyle::Rings;
    assert_eq!(f.app.root_project(), &expected);
    let h = history(&f);
    let noop = req(&mut sequence, Some(&current), rings.command.clone());
    edited(&exchange(&mut f, &send, &replies, &noop), false);
    assert_eq!(history(&f), h);
    let stale = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::ClearClipCursorClickFeedback { clip: id }]),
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
            feedback(id, ClipCursorClickStyle::Target),
            Edit::ClearClipCursorClickFeedback {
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
        batch(vec![Edit::ClearClipCursorClickFeedback { clip: id }]),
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
        panic!("clear Undo");
    };
    assert_eq!(f.app.root_project(), &expected);
    let redo = req(&mut sequence, Some(&undone), Command::Redo {});
    let Outcome::History {
        document: redone,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("clear Redo");
    };
    assert_eq!(f.app.root_project(), &original);
    let undo = req(&mut sequence, Some(&redone), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("cursor-click-feedback.ctproj");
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
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
