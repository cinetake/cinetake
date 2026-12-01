//! Authenticated Client -> MCP -> UI reads; generated Color and metadata only.
use super::focus_root::fresh;
use super::*;
use crate::automation::protocol::{
    AnimationChannel, ClipKeyInfo, ClipKeyValue, ClipKeysInspection, ClipPoseValue, DocumentRef,
    I64, TransitionEasing,
};
use ct_model::{Clip, ClipId, ClipSource, Easing, Group, MediaId, MediaInfo, MediaItem, Timeline};

fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}

fn keys(clip: ClipId, offset: u64, limit: u32) -> Command {
    Command::InspectClipKeys {
        clip: U64(clip.0),
        animation_channel: AnimationChannel::Opacity,
        offset: U64(offset),
        limit,
    }
}

fn page(reply: &Reply) -> &ClipKeysInspection {
    let Outcome::ClipKeysInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("literal clip key page expected");
    };
    inspection
}

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    let project = f.app.root_project().clone();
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
    );
    send.send(lines(&[call(100, request)])).unwrap();
    let reply = typed(&answer(f, replies));
    assert_eq!(f.app.root_project(), &project);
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
            f.app.has_open_live_edit()
        ),
        ui
    );
    reply
}

#[test]
fn actual_mcp_key_pages_cover_large_curves_retry_current_locked_busy_focus_without_changes() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-key-page-source.bin");
    let bytes = b"Generated metadata-only fixture; no decode, playback, hearing or device claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let child_clip = ClipId(701);
    let mut group = None;
    let mut expected = Vec::new();
    f.app
        .edit("Generated existing long animation", |project| {
            project.media.push(MediaItem {
                id: MediaId(900),
                path: source.clone(),
                name: "Unopened declared source".into(),
                cursor: None,
                info: MediaInfo {
                    duration: Time::from_millis(2000),
                    container: "declared metadata only".into(),
                    video: Vec::new(),
                    audio: Vec::new(),
                    file_size: bytes.len() as u64,
                    is_still_image: false,
                },
                provenance: None,
            });
            let mut child = Timeline::with_tracks(1);
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([30, 50, 70, 255]),
                Time::ZERO,
                None,
            );
            clip.id = child_clip;
            clip.transform.opacity.value = -0.0;
            for index in 0..137 {
                let time = Time(index * 11);
                let value = index as f32 / 256.0;
                let easing = [
                    Easing::Linear,
                    Easing::EaseIn,
                    Easing::EaseOut,
                    Easing::EaseInOut,
                    Easing::Hold,
                ][index as usize % 5];
                clip.transform.opacity.set_at(time, value, true);
                clip.transform.opacity.keyframes.last_mut().unwrap().easing = easing;
                expected.push(ClipKeyInfo {
                    time: I64(time.ticks()),
                    value: ClipKeyValue::Scalar {
                        value: ClipPoseValue::from_saved(value),
                    },
                    easing: easing.into(),
                });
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
            Ok(())
        })
        .unwrap();
    let group = group.unwrap();
    let root_clip = f.clip;
    f.app.state.selection = vec![root_clip];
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
    let missing = req(&mut sequence, None, keys(root_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let absent_child = req(&mut sequence, Some(&root), keys(child_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &absent_child)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let root_keys = req(&mut sequence, Some(&root), keys(root_clip, 0, 64));
    let empty_root = exchange(&mut f, &send, &replies, &root_keys);
    assert_eq!(page(&empty_root).key_count, U64(0));
    assert!(page(&empty_root).keys.is_empty());
    assert_eq!(page(&empty_root).next_offset, None);

    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.reopen_live_edit(
        f.app.doc.editor.undo_id(),
        "Raw key reads cannot finish this human edit",
    );
    f.app.state.selection = vec![child_clip];
    f.app.state.playhead = Time(29);
    f.app.player.seek(Time(29));
    f.app.state.timeline.range = Some((Time(5), Time(47)));
    let stale_root = req(&mut sequence, Some(&root), keys(child_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale_root)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let focused = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert!(focused.scope_locked && focused.busy);
    let current = focused.document;
    assert_eq!(current.focus, vec![U64(group.0)]);
    assert!(f.app.has_open_live_edit());
    for index in 0..5 {
        let mut wrong = current.clone();
        match index {
            0 => wrong.token.push('x'),
            1 => wrong.instance.0 += 1,
            2 => wrong.epoch.0 += 1,
            3 => wrong.revision.0 += 1,
            _ => wrong.focus.clear(),
        }
        let stale = req(&mut sequence, Some(&wrong), keys(child_clip, 0, 64));
        assert_eq!(
            exchange(&mut f, &send, &replies, &stale)
                .result
                .unwrap_err()
                .code,
            Code::StaleDocument
        );
    }
    let ancestor = req(&mut sequence, Some(&current), keys(root_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &ancestor)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let first_request = req(&mut sequence, Some(&current), keys(child_clip, 0, 64));
    let first = exchange(&mut f, &send, &replies, &first_request);
    assert_eq!(page(&first).keys.len(), 64);
    assert_eq!(page(&first).next_offset, Some(U64(64)));
    assert_eq!(exchange(&mut f, &send, &replies, &first_request), first);
    let mut all = page(&first).keys.clone();
    for (offset, count, next) in [(64, 64, Some(U64(128))), (128, 9, None)] {
        let request = req(&mut sequence, Some(&current), keys(child_clip, offset, 64));
        let reply = exchange(&mut f, &send, &replies, &request);
        assert_eq!(page(&reply).keys.len(), count);
        assert_eq!(page(&reply).next_offset, next);
        assert_eq!(page(&reply).key_count, U64(137));
        assert_eq!(page(&reply).document, current);
        assert_eq!(page(&reply).clip, U64(child_clip.0));
        assert_eq!(page(&reply).animation_channel, AnimationChannel::Opacity);
        assert_eq!(
            page(&reply).base_value,
            ClipKeyValue::Scalar {
                value: ClipPoseValue::from_saved(-0.0)
            }
        );
        all.extend(page(&reply).keys.clone());
    }
    assert_eq!(all, expected);
    assert_eq!(page(&first).keys[4].easing, TransitionEasing::Hold);
    let huge = req(
        &mut sequence,
        Some(&current),
        keys(child_clip, u64::MAX, 64),
    );
    let huge = exchange(&mut f, &send, &replies, &huge);
    assert_eq!(page(&huge).key_count, U64(137));
    assert!(page(&huge).keys.is_empty() && page(&huge).next_offset.is_none());
    for limit in [0, 65] {
        let invalid = req(&mut sequence, Some(&current), keys(child_clip, 0, limit));
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert!(f.app.has_open_live_edit());
    f.app.finish_live_edit();
    assert!(f.app.doc.editor.focus(Vec::new()));
    let stale_child = req(&mut sequence, Some(&current), keys(child_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale_child)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &first_request),
        first,
        "exact retry retains the old child snapshot after focus changes"
    );
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
