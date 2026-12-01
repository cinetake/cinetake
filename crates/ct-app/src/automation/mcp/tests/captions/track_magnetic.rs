//! Authenticated MCP -> ordinary packing/caption/sync edit -> one Undo/persistence.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{Clip, ClipSource, SyncGroupId, Track, TrackId};
use std::fs;

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    send.send(lines(&[call(100, request)])).unwrap();
    typed(&answer(f, replies))
}

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut value = request(*sequence);
    *sequence += 1;
    value.document = document.cloned();
    value.command = command;
    value
}

fn edit(sequence: &mut u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    next(sequence, Some(document), Command::EditBatch { operations })
}

fn set(track: U64, magnetic: bool) -> Edit {
    Edit::SetTrackMagnetic { track, magnetic }
}

fn document(reply: &Reply, changed: bool) -> DocumentRef {
    match reply.result.as_ref().unwrap() {
        Outcome::Edited {
            document,
            changed: actual,
            ..
        }
        | Outcome::History {
            document,
            changed: actual,
            ..
        } => {
            assert_eq!(*actual, changed);
            document.clone()
        }
        _ => panic!("ordinary edit/history receipt expected"),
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
fn actual_mcp_track_magnetic_packs_sync_and_caption_retry_rollback_undo_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].start = Time::from_millis(1000);
        project.timeline.tracks[0].clips[0].duration = Time::from_millis(1000);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(3000),
                    Time::from_millis(1000),
                    ClipSource::Color([100, 60, 20, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project.timeline.add_track(1);
        for start in [1000, 3000] {
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::from_millis(start),
                        Time::from_millis(1000),
                        ClipSource::Color([20, 80, 100, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
        }
        for row in &mut project.timeline.tracks[..2] {
            row.clips[0].sync_group = Some(SyncGroupId(71));
            row.clips[1].sync_group = Some(SyncGroupId(72));
        }
        let mut locked = Track::new(TrackId(9000));
        locked.locked = true;
        project.timeline.tracks.push(locked);
        project.timeline.captions.add(
            Time::from_millis(1200),
            Time::from_millis(1700),
            "Manual caption follows normal packing".into(),
        );
        project.timeline.captions.cues[0].identifier = Some("retained-manual-cue".into());
        project.timeline.captions.cues[0].settings = "align:start".into();
        project.timeline.captions.cues[0].style.text.bold = true;
        project
            .timeline
            .add_marker(Time::from_millis(2500), "Root marker stays");
    });
    let target = U64(f.app.root_project().timeline.tracks[0].id.0);
    let selected = f
        .app
        .root_project()
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id)
        .collect();
    f.app.set_selection(selected);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let source = f.path("accepted-before-packing.ctproj");
    f.app.doc.save_as_new(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let original = f.app.root_project().clone();
    let settings = f.app.settings.clone();
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let mut expected = original.clone();
    expected.timeline.set_magnetic(0, true).unwrap();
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
    let mut sequence = 1;
    let inspect = next(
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
        panic!("initial reference");
    };
    let page = next(
        &mut sequence,
        Some(&initial.document),
        Command::InspectTracks {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::TracksInfo { inspection } =
        exchange(&mut f, &send, &replies, &page).result.unwrap()
    else {
        panic!("raw tracks");
    };
    assert_eq!(inspection.tracks[0].magnetic, Some(false));
    let change = edit(&mut sequence, &initial.document, vec![set(target, true)]);
    let changed = exchange(&mut f, &send, &replies, &change);
    let current = document(&changed, true);
    assert!(
        matches!(changed.result.as_ref().unwrap(), Outcome::Edited { operations, .. } if operations==&vec![EditResult::SetTrackMagnetic {track:target}])
    );
    assert_eq!(f.app.root_project(), &expected);
    for track in &expected.timeline.tracks[..2] {
        assert_eq!(track.clips[0].start, Time::ZERO);
        assert_eq!(track.clips[1].start, Time::from_millis(1000));
        assert_eq!(track.clips[0].sync_group, Some(SyncGroupId(71)));
        assert_eq!(track.clips[1].sync_group, Some(SyncGroupId(72)));
    }
    assert_eq!(
        (
            expected.timeline.captions.cues[0].start,
            expected.timeline.captions.cues[0].end
        ),
        (Time::from_millis(200), Time::from_millis(700))
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    let page = next(
        &mut sequence,
        Some(&current),
        Command::InspectTracks {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::TracksInfo { inspection } =
        exchange(&mut f, &send, &replies, &page).result.unwrap()
    else {
        panic!("packed tracks");
    };
    assert_eq!(inspection.tracks[0].magnetic, Some(true));
    let noop = edit(&mut sequence, &current, vec![set(target, true)]);
    document(&exchange(&mut f, &send, &replies, &noop), false);
    assert_eq!(history(&f), h);
    let stale = edit(&mut sequence, &initial.document, vec![set(target, false)]);
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let rollback = edit(
        &mut sequence,
        &current,
        vec![set(target, false), set(U64(9000), true)],
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let undo = next(&mut sequence, Some(&current), Command::Undo {});
    let undone = document(&exchange(&mut f, &send, &replies, &undo), true);
    assert_eq!(
        f.app.root_project(),
        &original,
        "one Undo restores gaps, cue and sync clocks"
    );
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(
        f.app.root_project(),
        &original,
        "retry must not reapply packing after Undo"
    );
    let redo = next(&mut sequence, Some(&undone), Command::Redo {});
    let redone = document(&exchange(&mut f, &send, &replies, &redo), true);
    assert_eq!(f.app.root_project(), &expected);
    let disable = edit(&mut sequence, &redone, vec![set(target, false)]);
    let disabled = document(&exchange(&mut f, &send, &replies, &disable), true);
    let mut unpacked = expected.clone();
    unpacked.timeline.set_magnetic(0, false).unwrap();
    assert_eq!(f.app.root_project(), &unpacked);
    assert_eq!(unpacked.timeline.tracks[0].clips[0].start, Time::ZERO);
    let undo = next(&mut sequence, Some(&disabled), Command::Undo {});
    document(&exchange(&mut f, &send, &replies, &undo), true);
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("packed-track.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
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
