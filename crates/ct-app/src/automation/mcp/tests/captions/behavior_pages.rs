//! Complete read pages through authenticated Client/MCP on generated Color metadata.
use super::focus_root::fresh;
use super::*;
use crate::automation::protocol::{
    ClipBehaviorKind, ClipBehaviorPhase, ClipBehaviorsInspection, DocumentRef,
};
use ct_model::{
    Clip, ClipId, ClipSource, Easing, Group, Keyframe, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}

fn command(clip: ClipId, offset: u64, limit: u32) -> Command {
    Command::InspectClipBehaviors {
        clip: U64(clip.0),
        offset: U64(offset),
        limit,
    }
}

fn page(reply: &Reply) -> &ClipBehaviorsInspection {
    let Outcome::ClipBehaviorsInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("complete raw behavior page expected")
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
fn actual_mcp_behavior_pages_read_every_row_with_current_refs_busy_locks_live_retry_and_no_changes()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let mut group = None;
    f.app.doc.editor.apply_root_untracked(|project| {
        let mut child = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        clip.id = child_clip;
        for index in 0..137 {
            let mut behavior = Behavior::new(
                BehaviorKind::ALL[index % 6],
                BehaviorPhase::ALL[index % 3],
                clip.duration,
            );
            behavior.amount = if index == 0 { -0.0 } else { index as f32 / 8.0 };
            behavior.cycles = (index % 9 + 1) as f32 / 2.0;
            behavior.progress.value = -0.0;
            behavior.progress.keyframes = vec![
                Keyframe {
                    time: Time(77),
                    value: 0.125,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(-13),
                    value: 0.875,
                    easing: Easing::EaseOut,
                },
                Keyframe {
                    time: Time(-13),
                    value: 0.25,
                    easing: Easing::EaseIn,
                },
            ];
            clip.transform.behaviors.push(behavior);
        }
        child.insert_clip(0, clip).unwrap();
        child.tracks[0].locked = true;
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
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
        project.timeline.tracks[1].locked = true;
        project.timeline.captions.add(
            Time(5),
            Time::from_millis(1000),
            "Retained manual <caption>".into(),
        );
        project.timeline.add_marker(Time(29), "Retained marker");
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
    let mut sequence = 1;
    let root = fresh(&mut f, &send, &replies, sequence).document;
    sequence += 1;
    let missing = next(&mut sequence, None, command(root_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let hidden_child = next(&mut sequence, Some(&root), command(child_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &hidden_child)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let empty = next(&mut sequence, Some(&root), command(root_clip, 0, 64));
    let empty = exchange(&mut f, &send, &replies, &empty);
    assert_eq!(page(&empty).total_count, U64(0));
    assert!(page(&empty).rows.is_empty() && page(&empty).next_offset.is_none());
    assert!(f.app.doc.editor.focus(vec![group]));
    let undo_id = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo_id, "Behavior pages cannot finish this human edit");
    f.app.state.pending = Some(crate::app::Pending::Quit);
    f.app.state.selection = vec![child_clip];
    f.app.state.playhead = Time(23);
    f.app.player.seek(Time(23));
    f.app.state.timeline.range = Some((Time(7), Time(47)));
    let stale = next(&mut sequence, Some(&root), command(child_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let focused = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert!(focused.scope_locked && focused.busy);
    let summary = serde_json::to_vec(focused.clips[0].behaviors.as_ref().unwrap()).unwrap();
    let raw = focused.clips[0].behaviors.as_ref().unwrap();
    assert_eq!(
        (
            raw.behavior_count,
            raw.behaviors.len(),
            raw.behaviors_truncated
        ),
        (U64(137), 32, true)
    );
    let current = focused.document;
    assert_eq!(current.focus, vec![U64(group.0)]);
    for index in 0..5 {
        let mut wrong = current.clone();
        match index {
            0 => wrong.token.push('x'),
            1 => wrong.instance.0 += 1,
            2 => wrong.epoch.0 += 1,
            3 => wrong.revision.0 += 1,
            _ => wrong.focus.clear(),
        }
        let invalid = next(&mut sequence, Some(&wrong), command(child_clip, 0, 64));
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::StaleDocument
        );
    }
    let ancestor = next(&mut sequence, Some(&current), command(root_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &ancestor)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let first_request = next(&mut sequence, Some(&current), command(child_clip, 0, 64));
    let first = exchange(&mut f, &send, &replies, &first_request);
    assert_eq!(page(&first).rows.len(), 64);
    assert_eq!(page(&first).next_offset, Some(U64(64)));
    assert_eq!(exchange(&mut f, &send, &replies, &first_request), first);
    let mut rows = page(&first).rows.clone();
    for (offset, count, next_offset) in [(64, 64, Some(U64(128))), (128, 9, None)] {
        let request = next(
            &mut sequence,
            Some(&current),
            command(child_clip, offset, 64),
        );
        let reply = exchange(&mut f, &send, &replies, &request);
        assert_eq!(page(&reply).document, current);
        assert_eq!(page(&reply).clip, U64(child_clip.0));
        assert_eq!(page(&reply).total_count, U64(137));
        assert_eq!(page(&reply).rows.len(), count);
        assert_eq!(page(&reply).next_offset, next_offset);
        rows.extend(page(&reply).rows.clone());
    }
    assert_eq!(rows.len(), 137);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.index, U64(index as u64));
        assert_eq!(
            row.kind,
            ClipBehaviorKind::from(BehaviorKind::ALL[index % 6])
        );
        assert_eq!(
            row.phase,
            ClipBehaviorPhase::from(BehaviorPhase::ALL[index % 3])
        );
        let amount = if index == 0 {
            "-0".to_owned()
        } else {
            (index as f32 / 8.0).to_string()
        };
        assert_eq!(row.amount.as_ref().unwrap().as_str(), amount);
        assert_eq!(
            row.cycles.as_ref().unwrap().as_str(),
            ((index % 9 + 1) as f32 / 2.0).to_string()
        );
        assert_eq!(row.progress.value.as_ref().unwrap().as_str(), "-0");
        assert_eq!(row.progress.key_count, U64(3));
        assert_eq!(
            row.progress.first_key,
            Some(crate::automation::protocol::I64(77))
        );
        assert_eq!(
            row.progress.last_key,
            Some(crate::automation::protocol::I64(-13))
        );
    }
    for offset in [137, u64::MAX] {
        let request = next(
            &mut sequence,
            Some(&current),
            command(child_clip, offset, 64),
        );
        let reply = exchange(&mut f, &send, &replies, &request);
        assert_eq!(page(&reply).total_count, U64(137));
        assert!(page(&reply).rows.is_empty() && page(&reply).next_offset.is_none());
    }
    for limit in [0, 65] {
        let request = next(&mut sequence, Some(&current), command(child_clip, 0, limit));
        assert_eq!(
            exchange(&mut f, &send, &replies, &request)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        serde_json::to_vec(read.clips[0].behaviors.as_ref().unwrap()).unwrap(),
        summary,
        "the old bounded first32 summary stays byte-exact"
    );
    assert!(f.app.has_open_live_edit() && f.app.state.pending.is_some());
    f.app.state.pending = None;
    f.app.finish_live_edit();
    assert!(f.app.doc.editor.focus(Vec::new()));
    let stale = next(&mut sequence, Some(&current), command(child_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &first_request),
        first,
        "retry retains the old child page snapshot after focus changes"
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
