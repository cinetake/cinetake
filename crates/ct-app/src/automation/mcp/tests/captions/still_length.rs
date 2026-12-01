//! Resize a returned FreezeFrame still through actual authenticated MCP.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationCreateKind, AnnotationCreateShape, Code, DocumentRef, Edit, EditResult, I64,
    SelectionCaption,
};
use ct_model::{ClipId, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Project, Speed};

fn ms(n: i64) -> Time {
    Time::from_millis(n)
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
    let mut r = request(*sequence);
    *sequence += 1;
    r.document = document.cloned();
    r.command = command;
    r
}
fn batch(edit: Edit) -> Command {
    Command::EditBatch {
        operations: vec![edit],
    }
}
fn resize(still: U64, length: i64) -> Command {
    batch(Edit::SetStillLength {
        clip: still,
        length: I64(ms(length).0),
    })
}
fn resized(reply: &Reply, still: U64, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual still resize expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![EditResult::SetStillLength {
            clip: still,
            stills: vec![still]
        }]
    );
    document.clone()
}
fn changed_history(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one normal Undo/Redo expected");
    };
    document
}
fn literal_clocks(f: &Fixture, still: U64, length: i64) {
    let c = f.app.root_project().timeline.clip(ClipId(still.0)).unwrap();
    assert_eq!(
        (c.start, c.duration, c.source_in, c.speed),
        (ms(550), ms(length), ms(2000), Speed::STILL)
    );
    let clocks: Vec<_> = f.app.root_project().timeline.tracks[0]
        .clips
        .iter()
        .map(|c| (c.start, c.duration, c.source_in, c.speed.ppm()))
        .collect();
    assert_eq!(
        clocks,
        vec![
            (ms(50), ms(500), ms(1000), 2_000_000),
            (ms(550), ms(length), ms(2000), 0),
            (ms(550 + length), ms(1500), ms(2000), 2_000_000),
        ]
    );
    assert_eq!(
        c.source,
        ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(3),
            audio_stream: None,
        }
    );
}

#[test]
fn actual_mcp_set_still_length_grow_shrink_cleanup_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-still-length-source.bin");
    let bytes = b"Generated saved Video metadata only; no playable media or decoder claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    f.app
        .edit(
            "Declared root video and ordinary caption clocks",
            |project| {
                project.settings.frame_rate = FrameRate::new(10, 1);
                project.timeline.add_track(1);
                project.media.push(MediaItem {
                    id: MediaId(901),
                    path: source.clone(),
                    name: "Declared resize source".into(),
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
                let c = &mut project.timeline.tracks[0].clips[0];
                c.start = ms(50);
                c.source = ClipSource::Media {
                    media: MediaId(901),
                    video_stream: Some(3),
                    audio_stream: None,
                };
                c.source_in = ms(1000);
                c.source_len = Some(ms(8000));
                c.speed = Speed::from_ppm(2_000_000);
                c.auto_sync_disabled = true;
                project
                    .timeline
                    .captions
                    .add(ms(100), ms(400), "Before".into());
                project
                    .timeline
                    .captions
                    .add(ms(400), ms(900), "Spanning".into());
                project
                    .timeline
                    .captions
                    .add(ms(1000), ms(1500), "After".into());
                project.timeline.add_marker(ms(250), "Before");
                project.timeline.add_marker(ms(750), "After");
                Ok(())
            },
        )
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    let position = ms(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((ms(200), ms(1800)));
    f.app.state.speed.freeze_length = ms(1234);
    let clipboard = f.app.root_project().timeline.copy_clips(&[f.clip]);
    f.app.state.clipboard = Some(clipboard);
    let ui = (
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        format!("{:?}", f.app.state.speed),
        format!("{:?}", f.app.state.clipboard),
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let overlay_track = U64(before.timeline.tracks[1].id.0);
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
    let freeze = req(
        &mut sequence,
        Some(&initial.document),
        batch(Edit::FreezeFrame {
            time: I64(ms(550).0),
            length: I64(ms(250).0),
        }),
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = exchange(&mut f, &send, &replies, &freeze).result.unwrap()
    else {
        panic!("create a normal still through FreezeFrame first");
    };
    let [EditResult::FreezeFrame { created }] = operations.as_slice() else {
        panic!("returned freeze IDs expected");
    };
    assert_eq!(created.len(), 1);
    let still = created[0];
    literal_clocks(&f, still, 250);
    let grow = req(&mut sequence, Some(&document), resize(still, 500));
    let grow_reply = exchange(&mut f, &send, &replies, &grow);
    let document = resized(&grow_reply, still, true);
    literal_clocks(&f, still, 500);
    assert_eq!(
        f.app.state.selection,
        vec![f.clip],
        "no implicit selection of returned stills"
    );
    assert_eq!(
        f.app
            .root_project()
            .timeline
            .markers
            .iter()
            .map(|m| m.time)
            .collect::<Vec<_>>(),
        vec![ms(250), ms(1250)]
    );
    // Author ordinary static content in the later removed interval. This uses
    // existing APIs, so both caption and clip-selection cleanup are real routes.
    let content = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::AddAnnotation {
                    track: overlay_track,
                    start: I64(ms(800).0),
                    duration: I64(ms(100).0),
                    kind: AnnotationCreateKind::Shape {
                        shape: AnnotationCreateShape::Rectangle,
                    },
                },
                Edit::AddCaption {
                    start: I64(ms(800).0),
                    end: I64(ms(900).0),
                    text: "Removed with inserted time".into(),
                },
            ],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = exchange(&mut f, &send, &replies, &content).result.unwrap()
    else {
        panic!("explicit temporary overlay and cue expected");
    };
    let [
        EditResult::AddAnnotation { clip: overlay },
        EditResult::AddCaption { caption },
    ] = operations.as_slice()
    else {
        panic!("the ordinary created content IDs expected");
    };
    let (overlay, caption) = (*overlay, *caption);
    let select = req(
        &mut sequence,
        Some(&document),
        Command::SelectClips {
            clips: vec![still, overlay],
        },
    );
    assert!(exchange(&mut f, &send, &replies, &select).result.is_ok());
    let select = req(
        &mut sequence,
        Some(&document),
        Command::SelectCaption {
            caption: SelectionCaption::Id(caption),
        },
    );
    assert!(exchange(&mut f, &send, &replies, &select).result.is_ok());
    let before_shrink = f.app.root_project().clone();
    let before_shrink_history = history(&f);
    let shrink = req(&mut sequence, Some(&document), resize(still, 100));
    let shrink_reply = exchange(&mut f, &send, &replies, &shrink);
    let current = resized(&shrink_reply, still, true);
    literal_clocks(&f, still, 100);
    assert!(
        f.app
            .root_project()
            .timeline
            .clip(ClipId(overlay.0))
            .is_none()
    );
    assert!(
        f.app
            .root_project()
            .timeline
            .captions
            .cue(ct_model::captions::CaptionId(caption.0))
            .is_none()
    );
    assert_eq!(f.app.state.selection, vec![ClipId(still.0)]);
    assert_eq!(f.app.state.timeline.captions.selected, None);
    let mut expected_captions = before.timeline.captions.clone();
    expected_captions.cues[1].end = ms(1000);
    expected_captions.cues[2].start = ms(1100);
    expected_captions.cues[2].end = ms(1600);
    assert_eq!(f.app.root_project().timeline.captions, expected_captions);
    assert_eq!(
        f.app
            .root_project()
            .timeline
            .markers
            .iter()
            .map(|m| m.time)
            .collect::<Vec<_>>(),
        vec![ms(250), ms(850)]
    );
    let shrunk = f.app.root_project().clone();
    let shrunk_history = history(&f);
    let noop = req(&mut sequence, Some(&current), resize(still, 100));
    resized(&exchange(&mut f, &send, &replies, &noop), still, false);
    assert_eq!(history(&f), shrunk_history);
    assert_eq!(
        exchange(&mut f, &send, &replies, &grow),
        grow_reply,
        "old grow retry returns its receipt without lengthening again"
    );
    assert_eq!(f.app.root_project(), &shrunk);
    assert_eq!(history(&f), shrunk_history);
    let stale = req(&mut sequence, Some(&document), resize(still, 200));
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
        Command::EditBatch {
            operations: vec![
                Edit::SetStillLength {
                    clip: still,
                    length: I64(ms(200).0),
                },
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
    assert_eq!(f.app.root_project(), &shrunk);
    assert_eq!(history(&f), shrunk_history);
    let undo = req(&mut sequence, Some(&current), Command::Undo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before_shrink);
    assert_eq!(f.app.doc.editor.undo_id(), before_shrink_history.1);
    assert_eq!(
        f.app.state.selection,
        vec![ClipId(still.0)],
        "Undo does not select restored content"
    );
    assert_eq!(f.app.state.timeline.captions.selected, None);
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &shrunk);
    let path = f.path("resized-still.ctproj");
    crate::automation::grant_save(&mut f.app, path.clone());
    let grants = req(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("explicit owned save grant expected");
    };
    let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(&mut f, &send, &replies, &save).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(Project::load(&path).unwrap(), shrunk);
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &shrunk
    );
    assert_eq!(
        (
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            format!("{:?}", f.app.state.speed),
            format!("{:?}", f.app.state.clipboard)
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(f.app.state.selection, vec![ClipId(still.0)]);
    assert_eq!(f.app.state.timeline.captions.selected, None);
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
