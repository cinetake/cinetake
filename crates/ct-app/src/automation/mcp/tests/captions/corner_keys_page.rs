//! Authenticated Client -> MCP -> UI reads; generated Color and metadata only.
use super::focus_root::fresh;
use super::*;
use crate::automation::protocol::{
    ClipCornerKeyInfo, ClipCornerKeysInspection, ClipPoseValue, DocumentRef, I64, TransitionEasing,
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
    Command::InspectClipCornerKeys {
        clip: U64(clip.0),
        corner_index: U64(2),
        offset: U64(offset),
        limit,
    }
}

fn page(reply: &Reply) -> &ClipCornerKeysInspection {
    let Outcome::ClipCornerKeysInfo { inspection } = reply.result.as_ref().unwrap() else {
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
        f.app.state.pending.clone(),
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
            f.app.state.pending.clone()
        ),
        ui
    );
    reply
}

#[test]
fn actual_mcp_corner_pages_cover_all_keys_retry_current_locked_live_pending_focus_without_changes()
{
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
                ClipSource::Media {
                    media: MediaId(900),
                    video_stream: None,
                    audio_stream: Some(4),
                },
                Time(37),
                Some(Time::from_millis(10000)),
            );
            clip.id = child_clip;
            clip.transform.corner_pin = Some(ct_model::motion::CornerPin::default());
            clip.transform.corner_pin.as_mut().unwrap().points[2].value = [-0.0, 2.25];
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
                let channel = &mut clip.transform.corner_pin.as_mut().unwrap().points[2];
                channel.set_at(time, [value, -value], true);
                channel.keyframes.last_mut().unwrap().easing = easing;
                expected.push(ClipCornerKeyInfo {
                    time: I64(time.ticks()),
                    value: [
                        ClipPoseValue::from_saved(value),
                        ClipPoseValue::from_saved(-value),
                    ],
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
    assert_eq!(
        empty_root.result.unwrap_err().code,
        Code::NotFound,
        "existing containing clip without a pin has no corner page"
    );

    assert!(f.app.doc.editor.focus(vec![group]));
    let undo_id = f.app.doc.editor.undo_id();
    assert!(undo_id.is_some());
    f.app
        .reopen_live_edit(undo_id, "Raw corner reads cannot finish this human edit");
    f.app.state.pending = Some(crate::app::Pending::Quit);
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
        assert_eq!(page(&reply).corner_index, U64(2));
        assert_eq!(
            page(&reply).base_value,
            [
                ClipPoseValue::from_saved(-0.0),
                ClipPoseValue::from_saved(2.25)
            ]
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
    for corner_index in [0, 1, 3] {
        let request = req(
            &mut sequence,
            Some(&current),
            Command::InspectClipCornerKeys {
                clip: U64(child_clip.0),
                corner_index: U64(corner_index),
                offset: U64(0),
                limit: 64,
            },
        );
        let reply = exchange(&mut f, &send, &replies, &request);
        assert_eq!(page(&reply).corner_index, U64(corner_index));
        assert_eq!(page(&reply).key_count, U64(0));
        assert!(page(&reply).keys.is_empty() && page(&reply).next_offset.is_none());
    }
    assert!(f.app.has_open_live_edit());
    assert_eq!(f.app.state.pending, Some(crate::app::Pending::Quit));
    f.app.state.pending = None;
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
    let root_now = fresh(&mut f, &send, &replies, sequence).document;
    sequence += 1;
    f.app.doc.editor.apply_root_untracked(|project| {
        let duplicate = project.timeline.tracks[0].clips[0].clone();
        project.timeline.tracks[1].clips.push(duplicate);
    });
    let ambiguous = fresh(&mut f, &send, &replies, sequence).document;
    sequence += 1;
    let duplicate = req(&mut sequence, Some(&ambiguous), keys(root_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &duplicate)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    let stale_revision = req(&mut sequence, Some(&root_now), keys(root_clip, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale_revision)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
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
