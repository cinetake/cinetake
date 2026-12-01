//! Authenticated saved matte editing and shared-renderer literal coverage modes.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipMatteMode, DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipSource, Group, Project, Timeline, TrackId,
    matte::{Matte, MatteMode, MatteSource},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}
fn setting(clip: U64, track: TrackId, mode: ClipMatteMode) -> Edit {
    Edit::SetClipTrackMatte {
        clip,
        matte_track: U64(track.0),
        matte_mode: mode,
    }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn edited(reply: &Reply, changed: bool, expected: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("matte edit")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, expected);
    document.clone()
}
fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one history step")
    };
    document
}
fn frame(project: &Project, mode: Option<MatteMode>) {
    let rgba = ct_engine::export::render_frame(project, Time::ZERO, [64, 48], None).unwrap();
    assert_eq!(rgba.len(), 64 * 48 * 4);
    // Fixed literals: the mask is opaque everywhere; its center is white and
    // outside is black. Alpha/Luma inversion requires no guessed luma weights.
    for (x, y, center) in [(4usize, 4usize, false), (32, 24, true)] {
        let red = match mode {
            None | Some(MatteMode::Alpha) => true,
            Some(MatteMode::AlphaInverted) => false,
            Some(MatteMode::Luma) => center,
            Some(MatteMode::LumaInverted) => !center,
        };
        let expected = if red {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        let pixel = &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert!(
            pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "{mode:?} ({x},{y}): {pixel:?}"
        );
    }
}

#[test]
fn actual_mcp_matte_four_modes_hidden_source_retry_atomic_history_noop_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    let clip = U64(id.0);
    let owner = f.app.doc.editor.owner();
    let mut source = None;
    let mut partner = None;
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [64, 48];
        p.settings.background = [0, 0, 255, 255];
        let target = &mut p.timeline.tracks[0].clips[0];
        target.source = ClipSource::Color([255, 0, 0, 255]);
        target.name = Some("Saved matte receiver".into());
        target.audio.volume.set_at(Time(31), 0.25, true);
        p.timeline.add_track(1);
        p.timeline.add_track(2);
        let mut mask = Timeline::with_tracks(2);
        mask.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([0, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
        let mut white = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([255; 4]),
            Time::ZERO,
            None,
        );
        white.transform.scale.value = 0.5;
        mask.insert_clip(1, white).unwrap();
        p.timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(mask))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        source = Some(p.timeline.tracks[1].id);
        p.timeline.tracks[1].hidden = true;
        p.timeline.tracks[1].locked = true;
        let other = p
            .timeline
            .insert_clip(2, p.timeline.tracks[0].clips[0].clone())
            .unwrap();
        p.timeline.link_clips(&[id, other]).unwrap();
        partner = Some(other);
        p.timeline.tracks[2].hidden = true;
        p.timeline.add_marker(Time(29), "Retained marker");
        p.timeline.captions.add(
            Time::from_millis(500),
            Time::from_millis(1000),
            "Retained caption".into(),
        );
    });
    let source = source.unwrap();
    f.app.set_selection(vec![id, partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let source_row = original.timeline.tracks[1].clone();
    frame(&original, None);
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    for name in ["set_clip_track_matte", "clear_clip_matte"] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
    }
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let change = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![setting(clip, source, ClipMatteMode::Luma)]),
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&reply, true, &[EditResult::SetClipTrackMatte { clip }]);
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Track(source),
        mode: MatteMode::Luma,
    });
    assert_eq!(f.app.root_project(), &expected);
    frame(f.app.root_project(), Some(MatteMode::Luma));
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    for operations in [
        vec![setting(clip, source, ClipMatteMode::Luma)],
        vec![
            Edit::ClearClipMatte { clip },
            setting(clip, source, ClipMatteMode::Luma),
        ],
    ] {
        let results: Vec<_> = operations
            .iter()
            .map(|edit| match edit {
                Edit::ClearClipMatte { .. } => EditResult::ClearClipMatte { clip },
                _ => EditResult::SetClipTrackMatte { clip },
            })
            .collect();
        let req = next(&mut sequence, Some(&document), batch(operations));
        edited(&exchange(&mut f, &send, &replies, &req), false, &results);
        assert_eq!(history(&f), h);
    }
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            setting(clip, source, ClipMatteMode::Alpha),
            Edit::ClearClipMatte {
                clip: U64(u64::MAX),
            },
        ]),
    );
    let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::ClearClipMatte { clip }]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert!(read.clips.iter().any(|row| row.id == clip));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let saved = f.path("track-matte-luma.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    frame(reopened.root_project(), Some(MatteMode::Luma));
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    frame(f.app.root_project(), None);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &expected);
    for mode in [
        ClipMatteMode::Alpha,
        ClipMatteMode::AlphaInverted,
        ClipMatteMode::LumaInverted,
        ClipMatteMode::Luma,
    ] {
        let req = next(
            &mut sequence,
            Some(&document),
            batch(vec![setting(clip, source, mode)]),
        );
        document = edited(
            &exchange(&mut f, &send, &replies, &req),
            true,
            &[EditResult::SetClipTrackMatte { clip }],
        );
        expected.timeline.tracks[0].clips[0]
            .effects
            .matte
            .as_mut()
            .unwrap()
            .mode = mode.into();
        assert_eq!(f.app.root_project(), &expected);
        assert_eq!(f.app.root_project().timeline.tracks[1], source_row);
        frame(f.app.root_project(), Some(mode.into()));
    }
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![Edit::ClearClipMatte { clip }]),
    );
    document = edited(
        &exchange(&mut f, &send, &replies, &req),
        true,
        &[EditResult::ClearClipMatte { clip }],
    );
    assert_eq!(f.app.root_project(), &original);
    frame(f.app.root_project(), None);
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![Edit::ClearClipMatte { clip }]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[EditResult::ClearClipMatte { clip }],
    );
    assert_eq!(history(&f), h);
    let saved = f.path("track-matte-cleared.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human matte gesture");
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![setting(clip, source, ClipMatteMode::Luma)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.finish_live_edit();
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![Edit::ClearClipMatte { clip }]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
    // Separate observation after finishing the manual gesture: unrelated raw
    // NaN and zero signs must not turn a net matte no-op into a history edit.
    f.app.doc.editor.apply_root_untracked(|p| {
        let target = &mut p.timeline.tracks[0].clips[0];
        target.audio.volume.value = f32::from_bits(0x7fc00023);
        target.transform.rotation.value = -0.0;
    });
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![
            Edit::ClearClipMatte { clip },
            setting(clip, source, ClipMatteMode::Luma),
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[
            EditResult::ClearClipMatte { clip },
            EditResult::SetClipTrackMatte { clip },
        ],
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    let mixed = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![
            Edit::SetClipMatteMode {
                clip,
                matte_mode: ClipMatteMode::Alpha,
            },
            setting(clip, source, ClipMatteMode::Luma),
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &mixed),
        false,
        &[
            EditResult::SetClipMatteMode { clip },
            EditResult::SetClipTrackMatte { clip },
        ],
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .value
            .to_bits(),
        0x7fc00023
    );
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .rotation
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
