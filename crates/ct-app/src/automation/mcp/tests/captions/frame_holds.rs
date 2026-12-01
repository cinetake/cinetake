//! Actual MCP frame insertion and saved source clocks; no media decoder is invoked.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipTrimEdge, Code, DocumentRef, Edit, EditResult, I64};
use ct_model::{ClipId, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Project, Speed};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn batch(edit: Edit) -> Command {
    Command::EditBatch {
        operations: vec![edit],
    }
}
fn created(reply: &Reply, freeze: bool) -> (DocumentRef, ClipId) {
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one frame-insertion edit expected");
    };
    let ids = match operations.as_slice() {
        [EditResult::FreezeFrame { created }] if freeze => created,
        [EditResult::HoldFrames { created }] if !freeze => created,
        _ => panic!("the exact frame-insertion result expected"),
    };
    assert_eq!(ids.len(), 1);
    assert_ne!(ids[0].0, 0);
    (document.clone(), ClipId(ids[0].0))
}
fn changed_history(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one ordinary Undo/Redo expected");
    };
    document
}
fn clocks(f: &Fixture) -> Vec<(Time, Time, Time, u32)> {
    f.app.root_project().timeline.tracks[0]
        .clips
        .iter()
        .map(|c| (c.start, c.duration, c.source_in, c.speed.ppm()))
        .collect()
}
fn assert_still(f: &Fixture, id: ClipId, start: Time, length: Time, source: Time) {
    let still = f.app.root_project().timeline.clip(id).unwrap();
    assert_eq!(
        (still.start, still.duration, still.source_in, still.speed),
        (start, length, source, Speed::STILL)
    );
    assert_eq!(still.source_len, Some(ms(8000)));
    assert_eq!(
        still.source,
        ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(3),
            audio_stream: None,
        }
    );
}
fn save(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
    expected: &Project,
) {
    let path = f.path("inserted-freeze.ctproj");
    crate::automation::grant_save(&mut f.app, path.clone());
    let grants = req(sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(f, send, replies, &grants).result.unwrap()
    else {
        panic!("explicit generated save grant expected");
    };
    let request = req(sequence, Some(document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(f, send, replies, &request).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(&Project::load(&path).unwrap(), expected);
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        expected
    );
}

#[test]
fn actual_mcp_frame_holds_freeze_rollback_retry_undo_reopen_and_project_rate_edges() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-frame-hold-source.bin");
    let bytes = b"Generated saved Video metadata fixture only; no playable media or decode claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    f.app
        .edit("Declared trimmed two-speed video source", |project| {
            project.settings.frame_rate = FrameRate::new(10, 1);
            project.media.push(MediaItem {
                id: MediaId(901),
                path: source.clone(),
                name: "Declared frame-hold source".into(),
                cursor: None,
                info: MediaInfo {
                    duration: ms(8000),
                    container: "declared metadata only".into(),
                    video: vec![ct_model::media::VideoStreamInfo {
                        index: 3,
                        width: 64,
                        height: 48,
                        frame_rate: Some(FrameRate::FPS_60),
                        codec: "declared-only".into(),
                        pixel_format: "declared-only".into(),
                        rotation: 0,
                        bit_rate: None,
                        title: None,
                    }],
                    audio: Vec::new(),
                    file_size: bytes.len() as u64,
                    is_still_image: false,
                },
                provenance: None,
            });
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.start = ms(50);
            clip.source = ClipSource::Media {
                media: MediaId(901),
                video_stream: Some(3),
                audio_stream: None,
            };
            clip.source_in = ms(1000);
            clip.source_len = Some(ms(8000));
            clip.speed = Speed::from_ppm(2_000_000);
            clip.auto_sync_disabled = true;
            project
                .timeline
                .captions
                .add(ms(100), ms(400), "Before freeze".into());
            project
                .timeline
                .captions
                .add(ms(400), ms(900), "Spans freeze".into());
            project
                .timeline
                .captions
                .add(ms(1000), ms(1500), "After freeze".into());
            project.timeline.add_marker(ms(250), "Before");
            project.timeline.add_marker(ms(750), "After");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    let position = ms(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((ms(200), ms(1800)));
    f.app.state.speed.freeze_length = ms(1234);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        format!("{:?}", f.app.state.speed),
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let before_history = history(&f);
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
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let freeze = Edit::FreezeFrame {
        time: I64(ms(550).0),
        length: I64(ms(250).0),
    };
    let rollback = req(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![
                freeze.clone(),
                Edit::DeleteClips {
                    clips: vec![U64(u64::MAX)],
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!(failure.code, Code::NotFound);
    assert_eq!(failure.operation, Some(1));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(
        history(&f),
        before_history,
        "a failed mixed batch inserts no time or Undo"
    );
    let freeze_request = req(
        &mut sequence,
        Some(&initial.document),
        batch(freeze.clone()),
    );
    let freeze_reply = exchange(&mut f, &send, &replies, &freeze_request);
    let (document, frozen_id) = created(&freeze_reply, true);
    assert_still(&f, frozen_id, ms(550), ms(250), ms(2000));
    assert_eq!(
        clocks(&f),
        vec![
            (ms(50), ms(500), ms(1000), 2_000_000),
            (ms(550), ms(250), ms(2000), 0),
            (ms(800), ms(1500), ms(2000), 2_000_000),
        ]
    );
    let mut expected_captions = before.timeline.captions.clone();
    expected_captions.cues[1].end = ms(1150);
    expected_captions.cues[2].start = ms(1250);
    expected_captions.cues[2].end = ms(1750);
    assert_eq!(f.app.root_project().timeline.captions, expected_captions);
    let mut expected_markers = before.timeline.markers.clone();
    expected_markers[1].time = ms(1000);
    assert_eq!(f.app.root_project().timeline.markers, expected_markers);
    assert_eq!(f.app.root_project().media, before.media);
    assert_eq!(f.app.root_project().settings, before.settings);
    let frozen = f.app.root_project().clone();
    let frozen_history = history(&f);
    let stale = req(&mut sequence, Some(&initial.document), batch(freeze));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &frozen);
    assert_eq!(history(&f), frozen_history);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let restored_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &freeze_request),
        freeze_reply,
        "exact retry must not reinsert a freeze after Undo"
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), restored_history);
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &frozen);
    save(&mut f, &send, &replies, &mut sequence, &document, &frozen);
    let current = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let undo = req(&mut sequence, Some(&current.document), Command::Undo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before);
    // Project10fps differs from the saved60fps source: first boundary after50ms
    // is100ms, so source1s + (100ms-50ms)*2 =1.1s, without source-FPS inference.
    let first = req(
        &mut sequence,
        Some(&document),
        batch(Edit::HoldFrames {
            clips: vec![U64(f.clip.0)],
            edge: ClipTrimEdge::Start,
            length: I64(ms(200).0),
        }),
    );
    let (document, first_id) = created(&exchange(&mut f, &send, &replies, &first), false);
    assert_still(&f, first_id, ms(50), ms(200), ms(1100));
    assert_eq!(
        clocks(&f),
        vec![
            (ms(50), ms(200), ms(1100), 0),
            (ms(250), ms(2000), ms(1000), 2_000_000),
        ]
    );
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before);
    // Last project boundary before2050ms is2000ms: source1s +1950ms*2 =4.9s.
    let last = req(
        &mut sequence,
        Some(&document),
        batch(Edit::HoldFrames {
            clips: vec![U64(f.clip.0)],
            edge: ClipTrimEdge::End,
            length: I64(ms(200).0),
        }),
    );
    let (_, last_id) = created(&exchange(&mut f, &send, &replies, &last), false);
    assert_still(&f, last_id, ms(2050), ms(200), ms(4900));
    assert_eq!(
        clocks(&f),
        vec![
            (ms(50), ms(2000), ms(1000), 2_000_000),
            (ms(2050), ms(200), ms(4900), 0),
        ]
    );
    assert_eq!(
        f.app.root_project().timeline.captions,
        before.timeline.captions
    );
    assert_eq!(
        f.app.root_project().timeline.markers,
        before.timeline.markers
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            format!("{:?}", f.app.state.speed)
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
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
