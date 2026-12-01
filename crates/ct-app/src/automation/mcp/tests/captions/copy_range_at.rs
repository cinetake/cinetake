//! Actual range copy of cropped 2x media and a returned normal freeze still.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::{Clip, ClipId, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Speed};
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
fn range(track: U64, time: i64) -> Edit {
    Edit::CopyRangeAt {
        start: I64(ms(1250).ticks()),
        end: I64(ms(2200).ticks()),
        time: I64(ms(time).ticks()),
        track,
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
fn actual_mcp_copy_range_crops_double_speed_and_still_with_exact_rows_retry_undo_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-range-copy-source.bin");
    let bytes = b"Generated saved video metadata only; never decoder input.";
    fs::write(&source, bytes).unwrap();
    let mut moving = None;
    f.app
        .edit("Declared range-copy source", |project| {
            project.settings.frame_rate = FrameRate::new(10, 1);
            project.timeline.tracks[0].clips[0].duration = ms(100);
            while project.timeline.tracks.len() < 5 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            project.media.push(MediaItem {
                id: MediaId(901),
                path: source.clone(),
                name: "Declared range source".into(),
                cursor: None,
                info: MediaInfo {
                    duration: ms(8000),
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
            let mut clip = Clip::new(
                ms(1000),
                ms(2000),
                ClipSource::Media {
                    media: MediaId(901),
                    video_stream: Some(7),
                    audio_stream: None,
                },
                ms(400),
                Some(ms(8000)),
            );
            clip.speed = Speed::from_ppm(2_000_000);
            clip.auto_sync_disabled = true;
            clip.audio.fade_in = ms(100);
            clip.audio.fade_out = ms(150);
            clip.transform.rotation.keyframes.push(ct_model::Keyframe {
                time: ms(1000),
                value: 20.0,
                easing: ct_model::Easing::Linear,
            });
            moving = Some(project.timeline.insert_clip(1, clip)?);
            project.timeline.captions.add(
                ms(1250),
                ms(2100),
                "Manual range cue stays in original lane".into(),
            );
            project.timeline.add_marker(ms(1500), "Lane marker stays");
            Ok(())
        })
        .unwrap();
    let moving = moving.unwrap();
    let target = U64(f.app.root_project().timeline.tracks[2].id.0);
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
            time: I64(ms(1500).ticks()),
            length: I64(ms(400).ticks()),
        }]),
    );
    let Outcome::Edited {
        document: before_ref,
        operations,
        ..
    } = exchange(&mut f, &send, &replies, &freeze).result.unwrap()
    else {
        panic!("normal frame freeze");
    };
    let [EditResult::FreezeFrame { created: stills }] = operations.as_slice() else {
        panic!("returned still");
    };
    assert_eq!(stills.len(), 1);
    assert!(
        f.app
            .root_project()
            .timeline
            .clip(ClipId(stills[0].0))
            .unwrap()
            .is_still()
    );
    f.app.state.clipboard = Some(f.app.root_project().timeline.copy_clips(&[moving]));
    let clipboard = f.app.state.clipboard.clone();
    f.app.set_selection(vec![moving]);
    f.app.state.playhead = ms(333) + Time(7);
    f.app.state.timeline.range = Some((ms(111), ms(888)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let mut expected = before.clone();
    let mut content = expected.timeline.copy_range(ms(1250), ms(2200));
    content.captions.clear();
    content.preserve_external_audio_sources = true;
    let expected_ids: Vec<_> = expected
        .timeline
        .paste(&content, ms(6000), 3)
        .unwrap()
        .into_iter()
        .map(|id| U64(id.0))
        .collect();
    let copy = req(
        &mut sequence,
        Some(&before_ref),
        batch(vec![range(target, 6000)]),
    );
    let reply = exchange(&mut f, &send, &replies, &copy);
    let Outcome::Edited {
        document: current,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("changed private range paste");
    };
    let current = current.clone();
    let [EditResult::CopyRangeAt { created }] = operations.as_slice() else {
        panic!("range result");
    };
    assert_eq!(created, &expected_ids);
    assert_eq!(created.len(), 3);
    assert_eq!(f.app.root_project(), &expected);
    let h = history(&f);
    assert!(expected.timeline.tracks[2].clips.is_empty());
    assert_eq!(expected.timeline.tracks[3].clips.len(), 3);
    let literals = [
        (6000, 250, 900, 2_000_000),
        (6250, 400, 1400, 0),
        (6650, 300, 1400, 2_000_000),
    ];
    for (id, (start, duration, source_in, speed)) in created.iter().zip(literals) {
        let clip = expected.timeline.clip(ClipId(id.0)).unwrap();
        assert_eq!(
            (clip.start, clip.duration, clip.source_in, clip.speed.ppm()),
            (ms(start), ms(duration), ms(source_in), speed)
        );
    }
    assert_eq!(
        expected
            .timeline
            .clip(ClipId(created[0].0))
            .unwrap()
            .transform
            .rotation
            .keyframes[0]
            .time,
        ms(750)
    );
    assert_eq!(
        expected
            .timeline
            .clip(ClipId(created[0].0))
            .unwrap()
            .audio
            .fade_in,
        Time::ZERO
    );
    assert_eq!(
        expected
            .timeline
            .clip(ClipId(created[2].0))
            .unwrap()
            .audio
            .fade_out,
        Time::ZERO
    );
    assert_eq!(expected.timeline.captions, before.timeline.captions);
    assert_eq!(expected.timeline.markers, before.timeline.markers);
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
        panic!("literal source clock readback");
    };
    let row = page.clips.iter().find(|row| row.id == created[0]).unwrap();
    assert_eq!(row.start, I64(ms(6000).ticks()));
    assert_eq!(
        row.source_clock.as_ref().unwrap().source_in,
        I64(ms(900).ticks())
    );
    assert_eq!(history(&f), h);
    assert_eq!(exchange(&mut f, &send, &replies, &copy), reply);
    assert_eq!(history(&f), h);
    let tiny = req(
        &mut sequence,
        Some(&current),
        batch(vec![Edit::CopyRangeAt {
            start: I64(ms(1500).ticks() - 1),
            end: I64(ms(1501).ticks()),
            time: I64(ms(10000).ticks()),
            track: target,
        }]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &tiny)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &expected);
    let collision = req(
        &mut sequence,
        Some(&current),
        batch(vec![range(target, 6000)]),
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
        batch(vec![range(target, 10000)]),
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
        batch(vec![range(target, 10000), range(target, 6000)]),
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!(failure.operation, Some(1));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let undo = req(&mut sequence, Some(&current), Command::Undo {});
    let Outcome::History {
        document: undone,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(exchange(&mut f, &send, &replies, &copy), reply);
    assert_eq!(f.app.root_project(), &before);
    let redo = req(&mut sequence, Some(&undone), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("copied-range.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    f.app
        .doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[4].locked = true);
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
    let h = history(&f);
    let destination = U64(locked.timeline.tracks[3].id.0);
    let lock = req(
        &mut sequence,
        Some(&fresh.document),
        batch(vec![range(destination, 12000)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &lock)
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
