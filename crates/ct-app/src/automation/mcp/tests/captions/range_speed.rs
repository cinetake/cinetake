//! Authenticated MCP metadata/history route; source bytes are not decoded.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::{
    Clip, ClipId, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Speed, Timeline,
    media::VideoStreamInfo,
};
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(f, replies))
}
fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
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
fn op(start: i64, end: i64, factor: u64) -> Edit {
    Edit::SpeedRange {
        start: I64(Time::from_millis(start).ticks()),
        end: I64(Time::from_millis(end).ticks()),
        factor_ppm: U64(factor),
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
#[test]
fn actual_mcp_range_speed_guarded_noop_material_retry_rollback_undo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("range-speed-declared-source.bin");
    let source_bytes =
        b"Owned metadata-only range speed fixture. Not a native media/decode acceptance.";
    std::fs::write(&source, source_bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut clip = ClipId(0);
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.frame_rate = FrameRate::new(10, 1);
        project.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared range metadata".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(8000),
                container: "metadata fixture".into(),
                file_size: source_bytes.len() as u64,
                is_still_image: false,
                audio: vec![],
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_60),
                    codec: "not decoded".into(),
                    pixel_format: "not decoded".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
            },
            provenance: None,
        });
        project.timeline = Timeline::with_tracks(2);
        clip = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Media {
                        media: MediaId(17),
                        video_stream: Some(3),
                        audio_stream: None,
                    },
                    Time::from_millis(1000),
                    Some(Time::from_millis(8000)),
                ),
            )
            .unwrap();
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(4000),
                    ClipSource::Color([20, 40, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project.timeline.captions.add(
            Time::from_millis(500),
            Time::from_millis(1500),
            "Retained manual cue".into(),
        );
        project
            .timeline
            .add_marker(Time::from_millis(1000), "Retained marker");
    });
    f.clip = clip;
    f.app.set_selection(vec![clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(400)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let original_history = history(&f);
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
        panic!("fresh root ref")
    };
    let noop = exchange(
        &mut f,
        &send,
        &replies,
        edit(2, &initial.document, vec![op(550, 850, 1_000_000)]),
    );
    assert!(
        matches!(noop.result, Ok(Outcome::Edited { changed: false, operations, .. })
        if operations == vec![EditResult::SpeedRange { start: I64(Time::from_millis(550).ticks()), end: I64(Time::from_millis(850).ticks()) }])
    );
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), original_history);
    let change = edit(3, &initial.document, vec![op(0, 2000, 2_000_000)]);
    let changed = exchange(&mut f, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one normal range tempo edit")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SpeedRange {
            start: I64(0),
            end: I64(Time::from_millis(1000).ticks())
        }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    assert_eq!(
        expected
            .timeline
            .speed_range(
                Time::ZERO,
                Time::from_millis(2000),
                Speed::from_ppm(2_000_000),
                Some(expected.settings.frame_rate),
                None
            )
            .unwrap(),
        (Time::ZERO, Time::from_millis(1000))
    );
    assert_eq!(f.app.root_project(), &expected);
    let new = f.app.root_project().timeline.clip(clip).unwrap();
    assert_eq!(
        (new.duration, new.speed.ppm(), new.source_in, new.source_len),
        (
            Time::from_millis(1000),
            2_000_000,
            Time::from_millis(1000),
            Some(Time::from_millis(8000))
        )
    );
    let changed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change.clone()), changed);
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(4, &document, vec![op(550, 850, 1_000_000)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), changed_history);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(5, &initial.document, vec![op(0, 1000, 2_000_000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let refusal = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            6,
            &document,
            vec![
                op(0, 1000, 500_000),
                Edit::DeleteClips {
                    clips: vec![U64(u64::MAX)],
                },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((refusal.code, refusal.operation), (Code::NotFound, Some(1)));
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(7, &document, vec![op(100, 500, 2_000_000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let path = f.path("range-speed.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(8);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one range speed Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(exchange(&mut f, &send, &replies, change), changed);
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
