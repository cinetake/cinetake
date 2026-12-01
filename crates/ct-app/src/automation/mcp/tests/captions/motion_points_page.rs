//! Complete raw path geometry through the authenticated Client/MCP read route.
use super::focus_root::fresh;
use super::*;
use crate::automation::protocol::{ClipMotionPathInfo, ClipMotionPointsInspection, DocumentRef};
use ct_model::{
    Animatable, Clip, ClipId, ClipSource, Easing, Group, Keyframe, MediaId, Timeline,
    motion::MotionPath,
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}

fn command(clip: ClipId, offset: u64, limit: u32) -> Command {
    Command::InspectClipMotionPoints {
        clip: U64(clip.0),
        offset: U64(offset),
        limit,
    }
}

fn page(reply: &Reply) -> &ClipMotionPointsInspection {
    let Outcome::ClipMotionPointsInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("motion point page expected")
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

fn point(index: usize) -> [f32; 2] {
    match index {
        0 => [0.0, -0.0],
        1 => [-0.0, 0.0],
        2 => [9_999_999.0, -9_999_999.0],
        _ => [index as f32 * 1_000_000.0, -(index as f32 / 8.0)],
    }
}

#[test]
fn actual_mcp_motion_point_pages_read_all_nested_geometry_refs_busy_locks_retry_and_observed_owner_revocation()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let empty_clip = ClipId(702);
    let mut group = None;
    f.app.doc.editor.apply_root_untracked(|project| {
        let mut child = Timeline::with_tracks(2);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        clip.id = child_clip;
        clip.transform.motion_path = Some(MotionPath {
            points: (0..137).map(point).collect(),
            progress: Animatable {
                value: -0.0,
                keyframes: vec![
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
                ],
            },
        });
        child.insert_clip(0, clip).unwrap();
        let clip = &mut child.tracks[0].clips[0];
        clip.source = ClipSource::Media {
            media: MediaId(902),
            video_stream: None,
            audio_stream: Some(7),
        };
        clip.source_in = Time(-99);
        child.tracks[0].locked = true;
        let mut empty = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([30, 40, 50, 255]),
            Time::ZERO,
            None,
        );
        empty.id = empty_clip;
        empty.transform.motion_path = Some(MotionPath {
            points: Vec::new(),
            progress: Animatable::constant(0.25),
        });
        child.insert_clip(1, empty).unwrap();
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
    for clip in [root_clip, group, child_clip] {
        let absent = next(&mut sequence, Some(&root), command(clip, 0, 64));
        assert_eq!(
            exchange(&mut f, &send, &replies, &absent)
                .result
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    assert!(f.app.doc.editor.focus(vec![group]));
    let undo_id = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo_id, "Motion point read cannot finish this human edit");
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
    let current = focused.document;
    let old_summary = focused
        .clips
        .iter()
        .find(|row| row.id == U64(child_clip.0))
        .unwrap()
        .motion_path
        .as_ref()
        .unwrap();
    let ClipMotionPathInfo::Saved {
        point_count,
        points,
        points_truncated,
        ..
    } = old_summary
    else {
        panic!("saved summary")
    };
    assert_eq!(*point_count, U64(137));
    assert_eq!(points.len(), 64);
    assert!(*points_truncated);
    let old_summary = serde_json::to_vec(old_summary).unwrap();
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
    let empty = next(&mut sequence, Some(&current), command(empty_clip, 0, 64));
    let empty = exchange(&mut f, &send, &replies, &empty);
    assert_eq!(page(&empty).total_count, U64(0));
    assert!(page(&empty).points.is_empty() && page(&empty).next_offset.is_none());
    let first_request = next(&mut sequence, Some(&current), command(child_clip, 0, 64));
    let first = exchange(&mut f, &send, &replies, &first_request);
    assert_eq!(page(&first).points.len(), 64);
    assert_eq!(page(&first).next_offset, Some(U64(64)));
    assert_eq!(exchange(&mut f, &send, &replies, &first_request), first);
    let mut all = page(&first).points.clone();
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
        assert_eq!(page(&reply).points.len(), count);
        assert_eq!(page(&reply).next_offset, next_offset);
        all.extend(page(&reply).points.clone());
    }
    assert_eq!(all.len(), 137);
    for (index, row) in all.iter().enumerate() {
        assert_eq!(row.index, U64(index as u64));
        let expected = point(index).map(|axis| Some(axis.to_string()));
        assert_eq!(
            row.point
                .each_ref()
                .map(|axis| axis.as_ref().map(|value| value.as_str().to_owned())),
            expected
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
        assert!(page(&reply).points.is_empty() && page(&reply).next_offset.is_none());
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
        serde_json::to_vec(
            read.clips
                .iter()
                .find(|row| row.id == U64(child_clip.0))
                .unwrap()
                .motion_path
                .as_ref()
                .unwrap()
        )
        .unwrap(),
        old_summary,
        "old first64 geometry and progress summary stays byte-exact"
    );
    assert!(f.app.has_open_live_edit() && f.app.state.pending.is_some());
    f.app.state.pending = None;
    f.app.finish_live_edit(); // Explicit fixture teardown, not a read side effect.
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
        "exact retry keeps its child-page receipt after an observed focus change"
    );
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
    // Restore only after the actual pipe has observed/revoked the replacement.
    f.app.doc.editor = previous;
    crate::automation::tick(&mut f.app, &f.ctx);
    assert!(!f.app.automation.view().enabled);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
