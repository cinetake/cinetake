//! Actual authenticated mode-only editing in one local Group, without source grants.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipMatteMode, DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipSource, Group, MediaId, Timeline, TrackId,
    matte::{Matte, MatteMode, MatteSource},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn setting(clip: U64, matte_mode: ClipMatteMode) -> Edit {
    Edit::SetClipMatteMode { clip, matte_mode }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn edited(reply: &Reply, changed: bool, clip: U64, count: usize) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("matte mode edit")
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![EditResult::SetClipMatteMode { clip }; count]
    );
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
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}
fn ui(f: &Fixture) -> (Vec<ct_model::ClipId>, Time, Time, Option<(Time, Time)>) {
    (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    )
}

#[test]
fn actual_mcp_matte_mode_nested_identity_source_preservation_retry_noop_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let owner = f.app.doc.editor.owner();
    let mut root_partner = None;
    let mut group = None;
    let mut child_clip = None;
    let mut child_partner = None;
    let mut empty = None;
    let source = MatteSource::Media(MediaId(u64::MAX)); // Saved and unresolved: no media file/import grant exists.
    f.app.doc.editor.apply_untracked(|p| {
        p.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
            source: MatteSource::Track(TrackId(0)),
            mode: MatteMode::Alpha,
        });
        p.timeline.add_track(1);
        p.timeline.add_track(2);
        let other = p
            .timeline
            .insert_clip(1, p.timeline.tracks[0].clips[0].clone())
            .unwrap();
        p.timeline.link_clips(&[root_clip, other]).unwrap();
        root_partner = Some(other);
        let mut child = Timeline::with_tracks(3);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([80, 120, 180, 255]),
            Time::ZERO,
            None,
        );
        clip.name = Some("Saved nested matte receiver".into());
        clip.effects.matte = Some(Matte {
            source,
            mode: MatteMode::Alpha,
        });
        clip.transform.position.set_at(Time(13), [-0.0, 23.0], true);
        clip.audio.volume.set_at(Time(17), 0.25, true);
        // Deliberately repeat the root ID; different track counts otherwise
        // allocate different initial clip IDs in the two independent scopes.
        let mut first_clip = clip.clone();
        first_clip.id = root_clip;
        let first = child.insert_clip(0, first_clip).unwrap();
        let other = child.insert_clip(1, clip.clone()).unwrap();
        child.link_clips(&[first, other]).unwrap();
        child_clip = Some(first);
        child_partner = Some(other);
        clip.effects.matte = None;
        empty = Some(child.insert_clip(2, clip).unwrap());
        child.captions.add(
            Time::from_millis(500),
            Time::from_millis(1000),
            "Retained nested caption".into(),
        );
        child.add_marker(Time(23), "Retained marker");
        group = Some(
            p.timeline
                .insert_clip(
                    2,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
    });
    let group = group.unwrap();
    let child_clip = child_clip.unwrap();
    let clip = U64(child_clip.0);
    let empty = U64(empty.unwrap().0);
    assert_eq!(
        child_clip, root_clip,
        "repeated IDs are interpreted only in the current focused timeline"
    );
    f.app.set_selection(vec![root_clip, root_partner.unwrap()]);
    crate::ui::groups::open(&mut f.app, group);
    f.app
        .set_selection(vec![child_clip, child_partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let child_ui = ui(&f);
    crate::ui::groups::navigate(&mut f.app, Vec::new());
    let original = f.app.root_project().clone();
    let settings = f.app.settings.clone();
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
    assert!(tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"]["properties"]["edit"]["enum"].as_array().unwrap().contains(&json!("set_clip_matte_mode")));
    let mut sequence = 1;
    let root = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert!(root.document.focus.is_empty());
    assert!(root.clips.iter().any(|row| row.id == U64(root_clip.0)));
    let enter = next(
        &mut sequence,
        Some(&root.document),
        Command::FocusGroup { clip: U64(group.0) },
    );
    let Outcome::GroupFocused { document, .. } =
        exchange(&mut f, &send, &replies, &enter).result.unwrap()
    else {
        panic!("local Group focus")
    };
    assert_eq!(document.focus, vec![U64(group.0)]);
    // A real focus transition advances ScopedEditor::navigation_revision once,
    // independently of saved content and both history directions.
    let before_history = (
        before_history.0.checked_add(1).unwrap(),
        before_history.1,
        before_history.2,
        before_history.3,
        before_history.4,
    );
    assert_eq!(document.revision.0, before_history.0);
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), before_history);
    assert_eq!(ui(&f), child_ui);
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(initial.document.focus, vec![U64(group.0)]);
    assert!(initial.clips.iter().any(|row| row.id == clip));
    let change = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![setting(clip, ClipMatteMode::Luma)]),
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&reply, true, clip, 1);
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .matte
        .as_mut()
        .unwrap()
        .mode = MatteMode::Luma;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only nested target mode changes, including no root ID fallback"
    );
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .effects
            .matte
            .unwrap()
            .source,
        source
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    for operations in [
        vec![setting(clip, ClipMatteMode::Luma)],
        vec![
            setting(clip, ClipMatteMode::Alpha),
            setting(clip, ClipMatteMode::Luma),
        ],
    ] {
        let count = operations.len();
        let req = next(&mut sequence, Some(&document), batch(operations));
        edited(&exchange(&mut f, &send, &replies, &req), false, clip, count);
        assert_eq!(history(&f), h);
    }
    for missing in [empty, U64(u64::MAX)] {
        let req = next(
            &mut sequence,
            Some(&document),
            batch(vec![
                setting(clip, ClipMatteMode::AlphaInverted),
                setting(missing, ClipMatteMode::Alpha),
            ]),
        );
        let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
        assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
        assert_eq!(f.app.root_project(), &expected);
        assert_eq!(history(&f), h);
    }
    let req = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![setting(clip, ClipMatteMode::Luma)]),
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
    assert_eq!(read.document.focus, vec![U64(group.0)]);
    assert!(read.clips.iter().any(|row| row.id == clip));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let saved = f.path("nested-matte-mode.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(
        reopened
            .root_project()
            .timeline
            .at_path(&[group])
            .unwrap()
            .tracks[0]
            .clips[0]
            .effects
            .matte
            .unwrap()
            .source,
        source
    );
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(ui(&f), child_ui);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &expected);
    for mode in [
        ClipMatteMode::AlphaInverted,
        ClipMatteMode::LumaInverted,
        ClipMatteMode::Alpha,
        ClipMatteMode::Luma,
    ] {
        let req = next(
            &mut sequence,
            Some(&document),
            batch(vec![setting(clip, mode)]),
        );
        document = edited(&exchange(&mut f, &send, &replies, &req), true, clip, 1);
        expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
            .effects
            .matte
            .as_mut()
            .unwrap()
            .mode = mode.into();
        assert_eq!(f.app.root_project(), &expected);
        assert_eq!(
            f.app.project().timeline.tracks[0].clips[0]
                .effects
                .matte
                .unwrap()
                .source,
            source
        );
    }
    f.app.doc.editor.apply_root_untracked(|p| {
        p.timeline.at_path_mut(&[group]).unwrap().tracks[0].locked = true
    });
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![setting(clip, ClipMatteMode::Luma)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_root_untracked(|p| {
        p.timeline.at_path_mut(&[group]).unwrap().tracks[0].locked = false
    });
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human mode gesture");
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![setting(clip, ClipMatteMode::Luma)]),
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
        batch(vec![setting(clip, ClipMatteMode::Luma)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
    assert_eq!(ui(&f), child_ui);
    assert_eq!(f.app.settings, settings);
    // Keep raw NaN observation separate from finishing the human gesture.
    f.app.doc.editor.apply_root_untracked(|p| {
        p.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
            .audio
            .volume
            .value = f32::from_bits(0x7fc00023)
    });
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![
            setting(clip, ClipMatteMode::Alpha),
            setting(clip, ClipMatteMode::Luma),
        ]),
    );
    edited(&exchange(&mut f, &send, &replies, &req), false, clip, 2);
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .value
            .to_bits(),
        0x7fc00023
    );
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .transform
            .position
            .keyframes[0]
            .value[0]
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
