//! Authenticated raw current-focus matte reads without resolving source references.
use super::*;
use crate::automation::protocol::{ClipMatteInfo, DocumentRef, Inspection};
use ct_model::{
    Clip, ClipId, ClipSource, Group, MediaId, Timeline, TrackId,
    matte::{Matte, MatteMode, MatteSource},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, offset: u64, limit: u32) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = Command::Inspect {
        clip_offset: U64(offset),
        marker_offset: U64(0),
        limit,
    };
    result
}

fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(inspection) = reply.result.as_ref().unwrap() else {
        panic!("raw matte Inspect response")
    };
    inspection
}

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    let project = serde_json::to_vec(f.app.root_project()).unwrap();
    let history = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    );
    let owner = f.app.doc.editor.owner();
    let ui = (
        f.app.doc.editor.path().to_vec(),
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        f.app.has_open_live_edit(),
        f.app.state.pending.is_some(),
    );
    send.send(lines(&[call(100, request)])).unwrap();
    let reply = typed(&answer(f, replies));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), project);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id(),
            f.app.doc.is_dirty(),
            f.app.doc.editor.identity_epoch()
        ),
        history
    );
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(
        (
            f.app.doc.editor.path().to_vec(),
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            f.app.has_open_live_edit(),
            f.app.state.pending.is_some()
        ),
        ui
    );
    reply
}

#[test]
fn actual_mcp_matte_current_child_raw_ids_busy_locks_retry_and_owner_replacement_preserve_model() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let mut group = None;
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
            source: MatteSource::Track(TrackId(0)),
            mode: MatteMode::AlphaInverted,
        });
        let mut child = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        clip.id = child_clip;
        child.insert_clip(0, clip).unwrap();
        let clip = &mut child.tracks[0].clips[0];
        clip.source = ClipSource::Media {
            media: MediaId(902),
            video_stream: None,
            audio_stream: Some(7),
        };
        clip.source_in = Time(-99);
        clip.effects.matte = Some(Matte {
            source: MatteSource::Media(MediaId(u64::MAX)),
            mode: MatteMode::LumaInverted,
        });
        child.tracks[0].locked = true;
        project.timeline.add_track(1);
        let mut wrapper = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(Time::from_millis(2000)),
        );
        wrapper.effects.matte = Some(Matte {
            source: MatteSource::Track(TrackId(u64::MAX)),
            mode: MatteMode::Luma,
        });
        group = Some(project.timeline.insert_clip(1, wrapper).unwrap());
        project.timeline.tracks[1].locked = true;
        project.timeline.add_track(2);
        project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([3, 2, 1, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    });
    let group = group.unwrap();
    f.app.set_selection(vec![root_clip]);
    f.app.state.playhead = Time(17);
    f.app.player.seek(Time(17));
    f.app.state.timeline.range = Some((Time(3), Time(31)));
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tool = answer(&mut f, &replies);
    assert_eq!(tool["result"]["tools"].as_array().unwrap().len(), 1);
    assert!(
        tool["result"]["tools"][0]["inputSchema"]["properties"]["command"]["description"]
            .as_str()
            .unwrap()
            .contains("canonical U64 decimal STRINGs copied literally, including0")
    );
    let mut sequence = 1;
    let first_request = next(&mut sequence, None, 0, 1);
    let first = exchange(&mut f, &send, &replies, &first_request);
    assert_eq!(page(&first).clip_count, U64(3));
    assert_eq!(page(&first).clips.len(), 1);
    assert_eq!(page(&first).clips[0].id, U64(root_clip.0));
    assert_eq!(page(&first).next_clip_offset, Some(U64(1)));
    assert_eq!(
        serde_json::to_value(&page(&first).clips[0].matte).unwrap(),
        json!({"kind":"track","track":"0","mode":"alpha_inverted"})
    );
    let root_ref = page(&first).document.clone();
    let wrapper_request = next(&mut sequence, Some(&root_ref), 1, 1);
    let wrapper = exchange(&mut f, &send, &replies, &wrapper_request);
    assert_eq!(page(&wrapper).clips[0].id, U64(group.0));
    assert_eq!(page(&wrapper).next_clip_offset, Some(U64(2)));
    assert_eq!(
        serde_json::to_value(&page(&wrapper).clips[0].matte).unwrap(),
        json!({"kind":"track","track":"18446744073709551615","mode":"luma"})
    );
    let absent_request = next(&mut sequence, Some(&root_ref), 2, 1);
    let absent = exchange(&mut f, &send, &replies, &absent_request);
    assert_eq!(page(&absent).clips[0].matte, Some(ClipMatteInfo::None {}));
    assert_eq!(page(&absent).next_clip_offset, None);
    let mut older = serde_json::to_value(&page(&absent).clips[0]).unwrap();
    older.as_object_mut().unwrap().remove("matte");
    assert_eq!(
        serde_json::from_value::<crate::automation::protocol::ClipInfo>(older)
            .unwrap()
            .matte,
        None
    );
    assert!(f.app.doc.editor.focus(vec![group]));
    let undo_id = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo_id, "Matte read cannot finish this human edit");
    f.app.state.pending = Some(crate::app::Pending::Quit);
    f.app.state.selection = vec![child_clip];
    let stale = next(&mut sequence, Some(&root_ref), 0, 64);
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let child_request = next(&mut sequence, None, 0, 64);
    let child = exchange(&mut f, &send, &replies, &child_request);
    assert!(page(&child).scope_locked && page(&child).busy);
    assert_eq!(page(&child).document.focus, vec![U64(group.0)]);
    assert_eq!(page(&child).clip_count, U64(1));
    assert_eq!(page(&child).clips[0].id, U64(child_clip.0));
    assert_eq!(
        serde_json::to_value(&page(&child).clips[0].matte).unwrap(),
        json!({"kind":"media","media":"18446744073709551615","mode":"luma_inverted"})
    );
    let repeated = next(&mut sequence, Some(&page(&child).document), 0, 64);
    let repeated = exchange(&mut f, &send, &replies, &repeated);
    assert_eq!(page(&repeated).clips[0].matte, page(&child).clips[0].matte);
    assert_eq!(page(&repeated).document, page(&child).document);
    assert_eq!(
        exchange(&mut f, &send, &replies, &first_request),
        first,
        "retry retains the old root containing-row snapshot in child focus"
    );
    assert!(f.app.has_open_live_edit() && f.app.state.pending.is_some());
    f.app.state.pending = None;
    f.app.finish_live_edit(); // Explicit fixture teardown, never a read side effect.
    let project = serde_json::to_vec(f.app.root_project()).unwrap();
    let counters = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    );
    let owner = f.app.doc.editor.owner();
    let replacement = f.app.doc.editor.clone();
    let previous = std::mem::replace(&mut f.app.doc.editor, replacement);
    assert_ne!(f.app.doc.editor.owner(), owner);
    // Actual pipe revocation precedes even an old cached metadata receipt.
    send.send(lines(&[call(100, &first_request)])).unwrap();
    let refused = answer(&mut f, &replies);
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"].get("structuredContent").is_none());
    assert!(!f.app.automation.view().enabled);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), project);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id(),
            f.app.doc.is_dirty(),
            f.app.doc.editor.identity_epoch()
        ),
        counters
    );
    f.app.doc.editor = previous;
    crate::automation::tick(&mut f.app, &f.ctx);
    assert!(
        !f.app.automation.view().enabled,
        "restoring old editor state cannot revive approval"
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
