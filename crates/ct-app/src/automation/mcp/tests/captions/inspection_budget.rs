//! Rich generated metadata remains pageable through the real framed service/MCP.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{MAX_REPLY_BYTES, encode_reply};
use ct_model::{Clip, ClipSource};

#[test]
fn actual_mcp_inspection_budget_pages_all_rows_retry_and_history_without_source_access() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|p| {
        p.timeline.tracks[0].clips.clear();
        p.timeline.markers.clear();
        for index in 0..64 {
            let mut clip = Clip::new(
                Time::from_millis(index * 1000),
                Time::from_millis(1000),
                ClipSource::Color([30, 60, 90, 255]),
                Time::ZERO,
                None,
            );
            clip.name = Some("\0".repeat(1024));
            for tick in 0..64 {
                clip.transform
                    .opacity
                    .set_at(Time(tick), f32::from_bits(1), true);
                clip.transform
                    .position
                    .set_at(Time(tick), [f32::from_bits(1); 2], true);
                clip.transform
                    .scale
                    .set_at(Time(tick), f32::from_bits(1), true);
                clip.transform
                    .rotation
                    .set_at(Time(tick), f32::from_bits(1), true);
            }
            p.timeline.insert_clip(0, clip).unwrap();
            p.timeline.add_marker(Time(index), "\0".repeat(1024));
        }
    });
    f.app.set_selection(Vec::new());
    f.app.state.playhead = Time(7);
    f.app.state.timeline.range = Some((Time(1), Time(9)));
    let original = f.app.root_project().clone();
    let expected_clips: Vec<_> = original.timeline.tracks[0]
        .clips
        .iter()
        .map(|c| U64(c.id.0))
        .collect();
    let expected_markers: Vec<_> = original
        .timeline
        .markers
        .iter()
        .map(|m| U64(m.id.0))
        .collect();
    let before = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    );
    let settings = f.app.settings.clone();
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
                |r| client.exchange(r),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut first = request(1);
    first.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let initial = exchange(&mut f, &send, &replies, &first);
    let mut reply = initial.clone();
    let mut clips = Vec::new();
    let mut markers = Vec::new();
    let mut clip_offset = 0;
    let mut marker_offset = 0;
    let mut sequence = 2;
    loop {
        assert!(encode_reply(&reply).unwrap().len() <= MAX_REPLY_BYTES);
        let Outcome::Inspection(page) = reply.result.unwrap() else {
            panic!("bounded inspection page");
        };
        assert_eq!((page.clip_count, page.marker_count), (U64(64), U64(64)));
        if sequence == 2 {
            assert!(
                page.clips.len() < 64 || page.markers.len() < 64,
                "fixture reaches adaptive paging"
            );
        }
        for clip in &page.clips {
            assert_eq!(clip.name.as_ref().unwrap(), &"\0".repeat(1024));
            let keys = clip.opacity_keys.as_ref().unwrap();
            assert_eq!(keys.key_count, U64(64));
            assert_eq!(keys.keys.len(), 64);
            assert!(!keys.keys_truncated);
        }
        clip_offset += page.clips.len() as u64;
        marker_offset += page.markers.len() as u64;
        clips.extend(page.clips.into_iter().map(|c| c.id));
        markers.extend(page.markers.into_iter().map(|m| m.id));
        assert_eq!(
            page.next_clip_offset,
            (clip_offset < 64).then_some(U64(clip_offset))
        );
        assert_eq!(
            page.next_marker_offset,
            (marker_offset < 64).then_some(U64(marker_offset))
        );
        if clip_offset == 64 && marker_offset == 64 {
            break;
        }
        assert!(sequence < 65);
        let mut next = request(sequence);
        next.document = Some(page.document);
        next.command = Command::Inspect {
            clip_offset: U64(clip_offset),
            marker_offset: U64(marker_offset),
            limit: 64,
        };
        reply = exchange(&mut f, &send, &replies, &next);
        sequence += 1;
    }
    assert_eq!(clips, expected_clips);
    assert_eq!(markers, expected_markers);
    assert_eq!(exchange(&mut f, &send, &replies, &first), initial);
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id(),
            f.app.doc.is_dirty()
        ),
        before
    );
    assert_eq!(f.app.settings, settings);
    assert!(f.app.state.selection.is_empty());
    assert_eq!(f.app.state.playhead, Time(7));
    assert_eq!(f.app.state.timeline.range, Some((Time(1), Time(9))));
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
