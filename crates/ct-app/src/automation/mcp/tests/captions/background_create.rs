//! Actual explicit-track procedural creation, raw clip read and ordinary history.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{BackgroundCreateKind, DocumentRef, Edit, EditResult, I64};
use ct_model::{Background, BackgroundKind, Clip, ClipId, ClipSource, Track, TrackId};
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
fn add(track: U64, start: i64, kind: BackgroundCreateKind) -> Edit {
    Edit::AddBackground {
        track,
        start: I64(ms(start).ticks()),
        duration: I64(ms(1000).ticks()),
        kind,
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
fn actual_mcp_add_background_reads_defaults_retries_rolls_back_undo_redo_and_reopens() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Generated background destination", |project| {
            project
                .timeline
                .captions
                .add(ms(2500), ms(2800), "Manual cue unchanged".into());
            project.timeline.add_marker(ms(500), "Marker unchanged");
            let mut locked = Track::new(TrackId(9000));
            locked.locked = true;
            project.timeline.tracks.push(locked);
            Ok(())
        })
        .unwrap();
    let target = U64(f.app.root_project().timeline.tracks[0].id.0);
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
        panic!("bootstrap");
    };
    let create = req(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![add(target, 2000, BackgroundCreateKind::Flow)],
        },
    );
    let reply = exchange(&mut f, &send, &replies, &create);
    let Outcome::Edited {
        document: current,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("background creation");
    };
    let current = current.clone();
    let [EditResult::AddBackground { clip }] = operations.as_slice() else {
        panic!("new background ID");
    };
    let clip = *clip;
    let mut expected = original.clone();
    let id = expected
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(2000),
                ms(1000),
                ClipSource::Background(Background::new(BackgroundKind::Flow)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_eq!(clip, U64(id.0));
    assert_eq!(f.app.root_project(), &expected);
    let accepted = f.app.root_project().timeline.clip(ClipId(clip.0)).unwrap();
    let ClipSource::Background(background) = &accepted.source else {
        panic!("literal source");
    };
    assert_eq!(
        background.colors,
        [
            [38, 52, 120, 255],
            [112, 64, 160, 255],
            [232, 110, 120, 255]
        ]
    );
    assert_eq!(
        (
            background.kind,
            background.speed,
            background.scale,
            background.angle
        ),
        (BackgroundKind::Flow, 1.0, 1.0, 30.0)
    );
    assert_eq!(accepted.source_in, Time::ZERO);
    assert_eq!(accepted.source_len, None);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &create), reply);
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
        panic!("created clip readback");
    };
    let row = page.clips.iter().find(|row| row.id == clip).unwrap();
    assert_eq!(row.track, target);
    assert_eq!(row.start, I64(ms(2000).ticks()));
    assert_eq!(row.duration, I64(ms(1000).ticks()));
    assert_eq!(row.source_clock.as_ref().unwrap().source_in, I64(0));
    assert_eq!(history(&f), h);
    let collision = req(
        &mut sequence,
        Some(&current),
        Command::EditBatch {
            operations: vec![add(target, 2000, BackgroundCreateKind::Bokeh)],
        },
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
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![add(target, 4000, BackgroundCreateKind::Waves)],
        },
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
        Command::EditBatch {
            operations: vec![
                add(target, 4000, BackgroundCreateKind::Gradient),
                add(U64(9000), 4000, BackgroundCreateKind::Radial),
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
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
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(exchange(&mut f, &send, &replies, &create), reply);
    assert_eq!(f.app.root_project(), &original);
    let redo = req(&mut sequence, Some(&undone), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("default-background.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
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
