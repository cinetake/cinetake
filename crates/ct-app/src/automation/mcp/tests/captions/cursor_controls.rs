//! Authenticated saved cursor-control route; declared cursor file is intentionally absent.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, media::VideoStreamInfo};
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(f, replies))
}
fn inspect(sequence: u64) -> Request {
    let mut request = request(sequence);
    request.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    request
}
fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
}
fn operations(clip: U64) -> Vec<Edit> {
    vec![
        Edit::SetClipCursorHidden { clip, hidden: true },
        Edit::SetClipCursorScale {
            clip,
            scale_ppm: U64(1_600_000),
        },
        Edit::SetClipCursorSmoothing {
            clip,
            smoothing_ppm: U64(600_000),
        },
    ]
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
#[test]
fn actual_mcp_cursor_controls_raw_read_noop_retry_rollback_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-cursor-screen.bin");
    let cursor = f.path("declared-absent-cursor.ctcursor");
    let source_bytes =
        b"Owned metadata-only cursor control fixture. No native cursor/render/decode proof.";
    std::fs::write(&source, source_bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    assert!(!cursor.exists());
    f.app.doc.editor.apply_untracked(|project| {
        project.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared screen".into(),
            cursor: Some(cursor.clone()),
            info: MediaInfo {
                duration: Time::from_millis(2000),
                container: "declared metadata".into(),
                file_size: source_bytes.len() as u64,
                is_still_image: false,
                audio: vec![],
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "not decoded".into(),
                    pixel_format: "not decoded".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(ct_model::media::stream_title::SCREEN.into()),
                }],
            },
            provenance: None,
        });
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        };
        clip.source_len = Some(Time::from_millis(2000));
        clip.cursor.smoothing = -0.0;
        clip.cursor.highlight = Some(ct_model::cursor_effects::CursorHighlight::default());
        clip.transform.position.set_at(Time(7), [12.0, 24.0], true);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
        );
    });
    let clip = U64(f.clip.0);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time(1), Time::from_millis(700)));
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
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("fresh cursor metadata")
    };
    let raw = initial.clips[0].cursor_controls.as_ref().unwrap();
    assert!(!raw.hidden);
    assert_eq!(raw.scale.as_ref().unwrap().as_str(), "1");
    assert_eq!(raw.smoothing.as_ref().unwrap().as_str(), "-0");
    let change = edit(2, &initial.document, operations(clip));
    let changed = exchange(&mut f, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations: applied,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one cursor-control batch")
    };
    assert_eq!(
        applied,
        &vec![
            EditResult::SetClipCursorHidden { clip },
            EditResult::SetClipCursorScale { clip },
            EditResult::SetClipCursorSmoothing { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.hidden = true;
    expected.timeline.tracks[0].clips[0].cursor.scale = 1.6;
    expected.timeline.tracks[0].clips[0].cursor.smoothing = 0.6;
    assert_eq!(f.app.root_project(), &expected);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change), changed);
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(3, &document, operations(clip))
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            4,
            &document,
            vec![
                Edit::SetClipCursorHidden {
                    clip,
                    hidden: false,
                },
                Edit::SetClipCursorScale {
                    clip: U64(u64::MAX),
                    scale_ppm: U64(1_000_000),
                },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                5,
                &initial.document,
                vec![Edit::SetClipCursorHidden {
                    clip,
                    hidden: false
                }]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(6))
        .result
        .unwrap()
    else {
        panic!("fresh raw controls")
    };
    let raw = read.clips[0].cursor_controls.as_ref().unwrap();
    assert!(raw.hidden);
    assert_eq!(raw.scale.as_ref().unwrap().as_str(), "1.6");
    assert_eq!(raw.smoothing.as_ref().unwrap().as_str(), "0.6");
    let path = f.path("cursor-controls.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(7);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one cursor batch Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .cursor
            .smoothing
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(!f.app.doc.editor.can_undo());
    let mut redo = request(8);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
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
    assert!(
        !cursor.exists(),
        "declaration is not cursor-file discovery or acquisition"
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
