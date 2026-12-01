//! Authenticated complete scalar progress-key reads on generated nested metadata.
use super::focus_root::fresh;
use super::*;
use crate::automation::protocol::{
    ClipProgressKeysInspection, ClipProgressTarget, DocumentRef, TransitionEasing,
};
use ct_model::{
    Animatable, Clip, ClipId, ClipSource, Easing, Group, Keyframe, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
    motion::MotionPath,
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}

fn command(clip: ClipId, target: ClipProgressTarget, offset: u64, limit: u32) -> Command {
    Command::InspectClipProgressKeys {
        clip: U64(clip.0),
        target,
        offset: U64(offset),
        limit,
    }
}

fn page(reply: &Reply) -> &ClipProgressKeysInspection {
    let Outcome::ClipProgressKeysInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("literal progress keys expected")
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

fn curve(base: f32) -> Animatable<f32> {
    Animatable {
        value: base,
        keyframes: (0..137)
            .map(|index| Keyframe {
                time: Time(match index {
                    0 => i64::MAX,
                    1 | 2 => -13,
                    _ => index * 11,
                }),
                value: match index {
                    0 => f32::from_bits(0x7fc00029),
                    1 => -0.0,
                    2 => f32::INFINITY,
                    _ => -(index as f32 / 8.0),
                },
                easing: Easing::ALL[index as usize % 5],
            })
            .collect(),
    }
}

#[test]
fn actual_mcp_progress_keys_page_both_nested_targets_all_keys_refs_busy_locks_and_retry_without_changes()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let behavior = ClipProgressTarget::Behavior { index: U64(33) };
    let path = ClipProgressTarget::MotionPath {};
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
        clip.transform.behaviors =
            vec![Behavior::new(BehaviorKind::Shake, BehaviorPhase::Exit, clip.duration); 34];
        clip.transform.behaviors[33].progress = curve(-0.0);
        clip.transform.motion_path = Some(MotionPath {
            points: Vec::new(),
            progress: curve(f32::NEG_INFINITY),
        });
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
    let missing = next(&mut sequence, None, command(root_clip, path, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    for target in [behavior, path] {
        let hidden = next(
            &mut sequence,
            Some(&root),
            command(child_clip, target, 0, 64),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &hidden)
                .result
                .unwrap_err()
                .code,
            Code::NotFound
        );
        let absent = next(
            &mut sequence,
            Some(&root),
            command(root_clip, target, 0, 64),
        );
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
        .reopen_live_edit(undo_id, "Progress read cannot finish this human edit");
    f.app.state.pending = Some(crate::app::Pending::Quit);
    f.app.state.selection = vec![child_clip];
    f.app.state.playhead = Time(23);
    f.app.player.seek(Time(23));
    f.app.state.timeline.range = Some((Time(7), Time(47)));
    let stale = next(
        &mut sequence,
        Some(&root),
        command(child_clip, behavior, 0, 64),
    );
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
    let legacy =
        serde_json::to_vec(&(&focused.clips[0].behaviors, &focused.clips[0].motion_path)).unwrap();
    let current = focused.document;
    for index in 0..5 {
        let mut wrong = current.clone();
        match index {
            0 => wrong.token.push('x'),
            1 => wrong.instance.0 += 1,
            2 => wrong.epoch.0 += 1,
            3 => wrong.revision.0 += 1,
            _ => wrong.focus.clear(),
        }
        let invalid = next(
            &mut sequence,
            Some(&wrong),
            command(child_clip, behavior, 0, 64),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::StaleDocument
        );
    }
    let mut receipt = None;
    for target in [behavior, path] {
        let ancestor = next(
            &mut sequence,
            Some(&current),
            command(root_clip, target, 0, 64),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &ancestor)
                .result
                .unwrap_err()
                .code,
            Code::NotFound
        );
        let first_request = next(
            &mut sequence,
            Some(&current),
            command(child_clip, target, 0, 64),
        );
        let first = exchange(&mut f, &send, &replies, &first_request);
        assert_eq!(page(&first).keys.len(), 64);
        assert_eq!(page(&first).next_offset, Some(U64(64)));
        assert_eq!(exchange(&mut f, &send, &replies, &first_request), first);
        let mut keys = page(&first).keys.clone();
        for (offset, count, next_offset) in [(64, 64, Some(U64(128))), (128, 9, None)] {
            let request = next(
                &mut sequence,
                Some(&current),
                command(child_clip, target, offset, 64),
            );
            let reply = exchange(&mut f, &send, &replies, &request);
            assert_eq!(page(&reply).document, current);
            assert_eq!(page(&reply).clip, U64(child_clip.0));
            assert_eq!(page(&reply).target, target);
            assert_eq!(page(&reply).total_count, U64(137));
            assert_eq!(
                serde_json::to_value(&page(&reply).base_value).unwrap(),
                if target == behavior {
                    json!("-0")
                } else {
                    json!(null)
                }
            );
            assert_eq!(page(&reply).keys.len(), count);
            assert_eq!(page(&reply).next_offset, next_offset);
            keys.extend(page(&reply).keys.clone());
        }
        assert_eq!(keys.len(), 137);
        for (index, key) in keys.iter().enumerate() {
            assert_eq!(key.index, U64(index as u64));
            assert_eq!(
                key.time.0,
                match index {
                    0 => i64::MAX,
                    1 | 2 => -13,
                    _ => index as i64 * 11,
                }
            );
            assert_eq!(key.easing, TransitionEasing::from(Easing::ALL[index % 5]));
            match index {
                0 | 2 => assert!(key.value.is_none()),
                1 => assert_eq!(key.value.as_ref().unwrap().as_str(), "-0"),
                _ => assert_eq!(
                    key.value.as_ref().unwrap().as_str(),
                    (-(index as f32 / 8.0)).to_string()
                ),
            }
        }
        for offset in [137, u64::MAX] {
            let request = next(
                &mut sequence,
                Some(&current),
                command(child_clip, target, offset, 64),
            );
            let reply = exchange(&mut f, &send, &replies, &request);
            assert_eq!(page(&reply).total_count, U64(137));
            assert!(page(&reply).keys.is_empty() && page(&reply).next_offset.is_none());
        }
        receipt = Some((first_request, first));
    }
    let absent = next(
        &mut sequence,
        Some(&current),
        command(
            child_clip,
            ClipProgressTarget::Behavior { index: U64(34) },
            0,
            64,
        ),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &absent)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    for limit in [0, 65] {
        let invalid = next(
            &mut sequence,
            Some(&current),
            command(child_clip, behavior, 0, limit),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        serde_json::to_vec(&(&read.clips[0].behaviors, &read.clips[0].motion_path)).unwrap(),
        legacy,
        "legacy summaries stay byte-exact"
    );
    let saved = &f.app.project().timeline.tracks[0].clips[0];
    assert_eq!(
        saved.transform.behaviors[33].progress.keyframes[0]
            .value
            .to_bits(),
        0x7fc00029
    );
    assert_eq!(
        saved
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .progress
            .keyframes[0]
            .value
            .to_bits(),
        0x7fc00029
    );
    assert!(
        saved
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points
            .is_empty()
    );
    assert!(f.app.has_open_live_edit() && f.app.state.pending.is_some());
    f.app.state.pending = None;
    f.app.finish_live_edit();
    assert!(f.app.doc.editor.focus(Vec::new()));
    let stale = next(
        &mut sequence,
        Some(&current),
        command(child_clip, behavior, 0, 64),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let (request, reply) = receipt.unwrap();
    assert_eq!(
        exchange(&mut f, &send, &replies, &request),
        reply,
        "retry retains its old target page after focus changes"
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
