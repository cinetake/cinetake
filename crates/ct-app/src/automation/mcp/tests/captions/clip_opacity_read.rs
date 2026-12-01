//! Raw saved opacity states over the actual authenticated MCP/pipe route.
use super::*;
use crate::automation::protocol::{ClipOpacity, Inspection};
use ct_model::{
    Clip, ClipSource, Group, Timeline,
    animation::{Easing, Keyframe},
};

fn opacity_bits(fixture: &Fixture) -> Vec<u32> {
    let mut values = Vec::new();
    for clip in fixture.app.root_project().timeline.clips_recursive() {
        values.push(clip.transform.opacity.value.to_bits());
        values.extend(
            clip.transform
                .opacity
                .keyframes
                .iter()
                .map(|key| key.value.to_bits()),
        );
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
    let bits = opacity_bits(fixture);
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
        opacity_bits(fixture),
        bits,
        "even signed-zero/raw authored bits cannot normalize during a read"
    );
    reply
}
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!("ordinary bounded clip inspection expected")
    };
    page
}

#[test]
fn actual_mcp_clip_opacity_pages_constants_custom_invalid_and_retry_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        for index in 1..=4 {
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
        let mut child_clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([60, 40, 20, 255]),
            Time::ZERO,
            None,
        );
        child_clip.transform.opacity.value = 0.9;
        child.insert_clip(0, child_clip).unwrap();
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(10_000),
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        let clips = &mut project.timeline.tracks[0].clips;
        clips[0].transform.opacity.value = 0.75;
        clips[1].transform.opacity.value = -0.0;
        clips[2].transform.opacity.value = f32::INFINITY;
        clips[3].transform.opacity.keyframes = vec![
            Keyframe {
                time: Time::ZERO,
                value: 0.2,
                easing: Easing::Linear,
            },
            Keyframe {
                time: Time::from_millis(1000),
                value: 0.8,
                easing: Easing::EaseInOut,
            },
        ];
        // Deliberately malformed authored metadata. Custom reports keys present,
        // never a validated curve or a center/playhead sample.
        clips[4].transform.opacity.value = f32::NEG_INFINITY;
        clips[4].transform.opacity.keyframes = vec![
            Keyframe {
                time: Time::from_millis(1000),
                value: f32::INFINITY,
                easing: Easing::Hold,
            },
            Keyframe {
                time: Time(-1),
                value: 0.4,
                easing: Easing::Linear,
            },
        ];
        clips[5].transform.opacity.value = 0.25;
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
    let mut request_page = request(1);
    request_page.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 2,
    };
    let first = exchange(&mut fixture, &send, &replies, &request_page);
    assert_eq!(page(&first).clip_count, U64(6));
    assert_eq!(page(&first).clips.len(), 2);
    assert_eq!(page(&first).next_clip_offset, Some(U64(2)));
    for (row, text) in page(&first).clips.iter().zip(["0.75", "-0"]) {
        let Some(ClipOpacity::Constant { value }) = &row.opacity else {
            panic!("exact finite saved constant expected")
        };
        assert_eq!(value.as_str(), text);
        assert_eq!(
            serde_json::to_value(&row.opacity).unwrap(),
            json!({"state":"constant","value":text})
        );
    }
    let mut next = request_page.clone();
    next.sequence = U64(2);
    next.document = Some(page(&first).document.clone());
    next.command = Command::Inspect {
        clip_offset: U64(2),
        marker_offset: U64(0),
        limit: 2,
    };
    let middle = exchange(&mut fixture, &send, &replies, &next);
    assert_eq!(
        page(&middle).clips[0].opacity,
        Some(ClipOpacity::Invalid {})
    );
    assert_eq!(page(&middle).clips[1].opacity, Some(ClipOpacity::Custom {}));
    assert_eq!(page(&middle).next_clip_offset, Some(U64(4)));
    next.sequence = U64(3);
    next.command = Command::Inspect {
        clip_offset: U64(4),
        marker_offset: U64(0),
        limit: 2,
    };
    let tail = exchange(&mut fixture, &send, &replies, &next);
    assert_eq!(
        page(&tail).clips[0].opacity,
        Some(ClipOpacity::Custom {}),
        "malformed keys are opaque presence, not admitted animation"
    );
    let Some(ClipOpacity::Constant { value }) = &page(&tail).clips[1].opacity else {
        panic!("containing Group constant expected")
    };
    assert_eq!(
        value.as_str(),
        "0.25",
        "read this Group's stored opacity, never the child's0.9"
    );
    assert_eq!(page(&tail).next_clip_offset, None);
    for row in &page(&tail).clips {
        let value = serde_json::to_value(&row.opacity).unwrap();
        assert!(value.get("keys").is_none() && value.get("sample").is_none());
    }
    fixture
        .app
        .reopen_live_edit(None, "Opacity read cannot finish human typing");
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
        "raw fixture changes also revoke an old explicit reference"
    );
    next.sequence = U64(5);
    next.document = None; // Bootstrap the changed state, including busy/locks.
    let busy = exchange(&mut fixture, &send, &replies, &next);
    assert!(page(&busy).busy && page(&busy).clips.iter().all(|clip| clip.locked));
    assert_eq!(page(&busy).clips[0].opacity, page(&first).clips[0].opacity);
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].transform.opacity.value = 1.25
    });
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &request_page),
        first,
        "exact retry retains the original bounded raw receipt"
    );
    next.sequence = U64(6);
    let updated = exchange(&mut fixture, &send, &replies, &next);
    let Some(ClipOpacity::Constant { value }) = &page(&updated).clips[0].opacity else {
        panic!("updated raw finite constant expected")
    };
    assert_eq!(
        value.as_str(),
        "1.25",
        "finite raw out-of-range is not setter admission or a clamped sample"
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit(); // Explicit generated fixture teardown only.
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
