//! Actual same-document private paste, including a normally created frame still.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::{ClipId, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem};
use std::fs;

fn ms(n: i64) -> Time {
    Time::from_millis(n)
}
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
fn duplicate(clips: Vec<U64>, time: i64, track: U64) -> Edit {
    Edit::DuplicateClipsAt {
        clips,
        time: I64(ms(time).ticks()),
        track,
    }
}
fn edited(reply: &Reply) -> (DocumentRef, Vec<U64>) {
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("ordinary private paste expected");
    };
    let [EditResult::DuplicateClipsAt { created }] = operations.as_slice() else {
        panic!("explicit destination receipt expected");
    };
    (document.clone(), created.clone())
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn reference(project: &mut ct_model::Project, id: ClipId, time: Time, index: usize) -> Vec<U64> {
    let mut content = project.timeline.copy_clips(&[id]);
    content.preserve_external_audio_sources = true;
    project
        .timeline
        .paste(&content, time, index)
        .unwrap()
        .into_iter()
        .map(|id| U64(id.0))
        .collect()
}

#[test]
fn actual_mcp_duplicate_at_copies_moving_and_returned_still_without_clipboard_history_or_source_loss()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-copy-source.bin");
    let bytes = b"Generated saved video metadata only; no decoder or native media claim.";
    fs::write(&source, bytes).unwrap();
    f.app
        .edit("Declared explicit copy source", |project| {
            project.settings.frame_rate = FrameRate::new(10, 1);
            while project.timeline.tracks.len() < 4 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            project.media.push(MediaItem {
                id: MediaId(901),
                path: source.clone(),
                name: "Declared copy source".into(),
                cursor: None,
                info: MediaInfo {
                    duration: ms(4000),
                    container: "declared-only".into(),
                    video: vec![ct_model::media::VideoStreamInfo {
                        index: 7,
                        width: 64,
                        height: 48,
                        frame_rate: Some(FrameRate::new(10, 1)),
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
            clip.duration = ms(4000);
            clip.source = ClipSource::Media {
                media: MediaId(901),
                video_stream: Some(7),
                audio_stream: None,
            };
            clip.source_len = Some(ms(4000));
            clip.auto_sync_disabled = true;
            project
                .timeline
                .captions
                .add(ms(1000), ms(1500), "Existing manual caption".into());
            project.timeline.add_marker(ms(2000), "Existing marker");
            Ok(())
        })
        .unwrap();
    f.app.state.clipboard = Some(f.app.root_project().timeline.copy_clips(&[f.clip]));
    let clipboard = f.app.state.clipboard.clone();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = ms(333) + Time(7);
    f.app.state.timeline.range = Some((ms(100), ms(900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let target1 = U64(f.app.root_project().timeline.tracks[1].id.0);
    let target2 = U64(f.app.root_project().timeline.tracks[2].id.0);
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
        panic!("bootstrap");
    };
    let freeze = req(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::FreezeFrame {
            time: I64(ms(500).ticks()),
            length: I64(ms(250).ticks()),
        }]),
    );
    let Outcome::Edited {
        document: before_ref,
        operations,
        ..
    } = exchange(&mut f, &send, &replies, &freeze).result.unwrap()
    else {
        panic!("normal frame creation");
    };
    let [EditResult::FreezeFrame { created }] = operations.as_slice() else {
        panic!("returned normal still");
    };
    assert_eq!(created.len(), 1);
    let still = created[0];
    assert!(
        f.app
            .root_project()
            .timeline
            .clip(ClipId(still.0))
            .unwrap()
            .speed
            .is_still()
    );
    let before = f.app.root_project().clone();
    let mut expected = before.clone();
    let moving = f.clip;
    let expected_a = reference(&mut expected, moving, ms(6000), 1);
    let copy_a = req(
        &mut sequence,
        Some(&before_ref),
        batch(vec![duplicate(vec![U64(moving.0)], 6000, target1)]),
    );
    let reply_a = exchange(&mut f, &send, &replies, &copy_a);
    let (ref_a, ids_a) = edited(&reply_a);
    assert_eq!(ids_a, expected_a);
    assert_eq!(f.app.root_project(), &expected);
    let after_a = expected.clone();
    let expected_b = reference(&mut expected, ClipId(still.0), ms(8000), 2);
    let copy_b = req(
        &mut sequence,
        Some(&ref_a),
        batch(vec![duplicate(vec![still], 8000, target2)]),
    );
    let reply_b = exchange(&mut f, &send, &replies, &copy_b);
    let (ref_b, ids_b) = edited(&reply_b);
    assert_eq!(ids_b, expected_b);
    assert_eq!(f.app.root_project(), &expected);
    let h = history(&f);
    let copied = f
        .app
        .root_project()
        .timeline
        .clip(ClipId(ids_b[0].0))
        .unwrap();
    let old = before.timeline.clip(ClipId(still.0)).unwrap();
    assert_eq!(copied.start, ms(8000));
    assert_eq!(copied.duration, ms(250));
    assert_eq!(copied.source_in, ms(500));
    assert_eq!(copied.source, old.source);
    assert!(copied.speed.is_still());
    assert_eq!(expected.timeline.captions, before.timeline.captions);
    assert_eq!(expected.timeline.markers, before.timeline.markers);
    let read = req(
        &mut sequence,
        Some(&ref_b),
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(&mut f, &send, &replies, &read).result.unwrap() else {
        panic!("copied still readback");
    };
    let row = page.clips.iter().find(|row| row.id == ids_b[0]).unwrap();
    assert_eq!(row.start, I64(ms(8000).ticks()));
    assert_eq!(row.duration, I64(ms(250).ticks()));
    let clock = row.source_clock.as_ref().unwrap();
    assert_eq!(clock.speed_ppm, U64(0));
    assert_eq!(clock.source_in, I64(ms(500).ticks()));
    assert_eq!(history(&f), h);
    assert_eq!(exchange(&mut f, &send, &replies, &copy_b), reply_b);
    assert_eq!(history(&f), h);
    let collision = req(
        &mut sequence,
        Some(&ref_b),
        batch(vec![duplicate(vec![still], 8000, target2)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &collision)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&f), h);
    let stale = req(
        &mut sequence,
        Some(&before_ref),
        batch(vec![duplicate(vec![still], 10000, target2)]),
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
        Some(&ref_b),
        batch(vec![
            duplicate(vec![U64(moving.0)], 10000, target1),
            duplicate(vec![still], 8000, target2),
        ]),
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!(failure.operation, Some(1));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let undo = req(&mut sequence, Some(&ref_b), Command::Undo {});
    let Outcome::History {
        document: undone,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo of second copy");
    };
    assert_eq!(f.app.root_project(), &after_a);
    assert_eq!(exchange(&mut f, &send, &replies, &copy_b), reply_b);
    assert_eq!(f.app.root_project(), &after_a);
    let redo = req(&mut sequence, Some(&undone), Command::Redo {});
    let Outcome::History { changed: true, .. } =
        exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("one Redo");
    };
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("explicit-copy.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    // Fixture-owned lock mutation refreshes the reference before the refusal.
    f.app
        .doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[3].locked = true);
    let locked = f.app.root_project().clone();
    let inspect = req(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(fresh) = exchange(&mut f, &send, &replies, &inspect).result.unwrap()
    else {
        panic!("fresh lock reference");
    };
    let lock_track = U64(locked.timeline.tracks[3].id.0);
    let h = history(&f);
    let request = req(
        &mut sequence,
        Some(&fresh.document),
        batch(vec![duplicate(vec![still], 12000, lock_track)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &request)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(f.app.root_project(), &locked);
    assert_eq!(history(&f), h);
    assert_eq!(fs::read(&source).unwrap(), bytes);
    assert_eq!(f.app.state.clipboard, clipboard);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
