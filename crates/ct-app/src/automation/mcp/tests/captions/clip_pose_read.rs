//! Raw authored pose over the authenticated MCP/pipe; no visual/source sampling.
use super::*;
use crate::automation::protocol::Inspection;
use ct_model::{
    Clip, ClipSource, Group, MediaId, Timeline,
    animation::{Easing, Keyframe},
};

fn pose_bits(fixture: &Fixture) -> Vec<u32> {
    let mut values = Vec::new();
    for clip in fixture.app.root_project().timeline.clips_recursive() {
        let t = &clip.transform;
        values.extend(t.position.value.map(f32::to_bits));
        values.extend([t.scale.value.to_bits(), t.rotation.value.to_bits()]);
        for key in &t.position.keyframes {
            values.extend(key.value.map(f32::to_bits));
        }
        values.extend(t.scale.keyframes.iter().map(|key| key.value.to_bits()));
        values.extend(t.rotation.keyframes.iter().map(|key| key.value.to_bits()));
    }
    values
}
fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
        fixture.app.doc.editor.path().to_vec(),
    );
    let bits = pose_bits(fixture);
    send.send(lines(&[call(100, request)])).unwrap();
    let reply = typed(&answer(fixture, replies));
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range,
            fixture.app.doc.editor.path().to_vec()
        ),
        ui
    );
    assert_eq!(
        pose_bits(fixture),
        bits,
        "readback preserves signed-zero and raw authored bits"
    );
    reply
}
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!("bounded saved clip inspection expected")
    };
    page
}
fn pose(reply: &Reply, index: usize) -> Value {
    let row = &page(reply).clips[index];
    assert!(
        row.pose.is_some(),
        "every new row includes a pose, including audio metadata"
    );
    serde_json::to_value(&row.pose).unwrap()
}

#[test]
fn actual_mcp_clip_pose_channels_paging_retry_and_busy_history_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        for index in 1..=3 {
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(index * 2000),
                        Time::from_millis(2000),
                        ClipSource::Color([20, 40, 60, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
        }
        let mut child = Timeline::with_tracks(1);
        let mut c = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([60, 40, 20, 255]),
            Time::ZERO,
            None,
        );
        c.transform.position.value = [88.0, 99.0];
        c.transform.scale.value = 2.0;
        c.transform.rotation.value = 18.0;
        child.insert_clip(0, c).unwrap();
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(8000),
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        let clips = &mut project.timeline.tracks[0].clips;
        clips[0].transform.position.value = [12.5, -0.0];
        clips[0].transform.scale.value = 0.75;
        clips[0].transform.rotation.value = -450.25;
        // Deliberately unprobed saved audio metadata; this read must not need a file.
        clips[1].source = ClipSource::Media {
            media: MediaId(999),
            video_stream: None,
            audio_stream: Some(7),
        };
        clips[1].transform.position.value = [-1.0, 2.0];
        clips[1].transform.scale.value = 0.0;
        clips[1].transform.rotation.value = -0.0;
        clips[2].transform.position.value = [f32::INFINITY, 0.0];
        clips[2].transform.position.keyframes = vec![Keyframe {
            time: Time(-1),
            value: [f32::NEG_INFINITY, 2.0],
            easing: Easing::Linear,
        }];
        clips[2].transform.scale.value = -2.0;
        clips[2].transform.rotation.value = f32::INFINITY;
        clips[3].transform.position.value = [1.0, f32::INFINITY];
        clips[3].transform.scale.keyframes = vec![Keyframe {
            time: Time(-1),
            value: f32::INFINITY,
            easing: Easing::Hold,
        }];
        clips[3].transform.rotation.keyframes = vec![Keyframe {
            time: Time::ZERO,
            value: 20.0,
            easing: Easing::Linear,
        }];
        clips[4].transform.position.value = [3.0, 4.0];
        clips[4].transform.scale.value = 1.25;
        clips[4].transform.rotation.value = 5.0;
    });
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    fixture.own_worker(thread::spawn(move || {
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
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 2,
    };
    let first = exchange(&mut fixture, &send, &replies, &inspect);
    assert_eq!(page(&first).clip_count, U64(5));
    assert_eq!(page(&first).clips.len(), 2);
    assert_eq!(page(&first).next_clip_offset, Some(U64(2)));
    assert_eq!(
        pose(&first, 0),
        json!({"position":{"state":"constant","value":["12.5","-0"]},"scale":{"state":"constant","value":"0.75"},"rotation":{"state":"constant","value":"-450.25"}})
    );
    assert_eq!(
        pose(&first, 1),
        json!({"position":{"state":"constant","value":["-1","2"]},"scale":{"state":"constant","value":"0"},"rotation":{"state":"constant","value":"-0"}})
    );
    let mut next = inspect.clone();
    next.sequence = U64(2);
    next.document = Some(page(&first).document.clone());
    next.command = Command::Inspect {
        clip_offset: U64(2),
        marker_offset: U64(0),
        limit: 2,
    };
    let middle = exchange(&mut fixture, &send, &replies, &next);
    assert_eq!(
        pose(&middle, 0),
        json!({"position":{"state":"custom"},"scale":{"state":"constant","value":"-2"},"rotation":{"state":"invalid"}})
    );
    assert_eq!(
        pose(&middle, 1),
        json!({"position":{"state":"invalid"},"scale":{"state":"custom"},"rotation":{"state":"custom"}})
    );
    next.sequence = U64(3);
    next.command = Command::Inspect {
        clip_offset: U64(4),
        marker_offset: U64(0),
        limit: 2,
    };
    let tail = exchange(&mut fixture, &send, &replies, &next);
    assert_eq!(
        pose(&tail, 0),
        json!({"position":{"state":"constant","value":["3","4"]},"scale":{"state":"constant","value":"1.25"},"rotation":{"state":"constant","value":"5"}}),
        "only the Group's own fields, not its child's transform"
    );
    assert_eq!(page(&tail).next_clip_offset, None);
    fixture
        .app
        .reopen_live_edit(None, "Pose reads cannot finish human typing");
    fixture
        .app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = true);
    next.sequence = U64(4);
    next.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 2,
    };
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &next)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument,
        "generated untracked changes invalidate an explicit old ref too"
    );
    next.sequence = U64(5);
    next.document = None; // Bootstrap the changed current state without bypassing guards.
    let busy = exchange(&mut fixture, &send, &replies, &next);
    assert!(page(&busy).busy && page(&busy).clips.iter().all(|row| row.locked));
    assert_eq!(pose(&busy, 0), pose(&first, 0));
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].transform.position.value[0] = 99.0
    });
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &inspect),
        first,
        "old exact sequence retains its original snapshot"
    );
    next.sequence = U64(6);
    let updated = exchange(&mut fixture, &send, &replies, &next);
    assert_eq!(
        pose(&updated, 0)["position"],
        json!({"state":"constant","value":["99","-0"]})
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit(); // Explicit generated fixture teardown only.
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
