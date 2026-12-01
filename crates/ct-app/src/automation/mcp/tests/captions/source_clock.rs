//! Actual bounded MCP/pipe reads each containing clip's saved clock, not children.
use super::*;
use crate::automation::protocol::{ClipSourceClock, ClipSourceLength, I64, Inspection};
use ct_model::{Clip, ClipSource, Group, MediaId, Speed, Timeline};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    let selected = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    send.send(lines(&[call(100, &request)])).unwrap();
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
    assert_eq!(fixture.app.state.selection, selected);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    reply
}

fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!("ordinary clip inspection expected");
    };
    page
}

#[test]
fn actual_mcp_paged_source_clocks_are_exact_containing_values_without_read_edits() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        let still = Clip::new(
            Time::from_millis(2000),
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        project.timeline.insert_clip(0, still).unwrap();
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([10, 20, 30, 255]),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        let group = Clip::new(
            Time::from_millis(4000),
            Time::from_millis(2000),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(Time::from_millis(2000)),
        );
        project.timeline.insert_clip(0, group).unwrap();
        // Install raw saved observations after the ordinary insertion helpers.
        // Inspection must report them, not invoke source-bound edit validation.
        let clips = &mut project.timeline.tracks[0].clips;
        clips[0].source = ClipSource::Media {
            media: MediaId(9_007_199_254_740_993),
            video_stream: Some(3),
            audio_stream: Some(7),
        };
        clips[0].source_in = Time(9_007_199_254_740_993);
        clips[0].source_len = Some(Time::ZERO);
        clips[0].speed = Speed::from_ppm(2_000_000);
        clips[1].source_in = Time(-17);
        clips[1].speed = Speed::STILL;
        clips[2].source_in = Time(-29);
        clips[2].source_len = Some(Time(-7));
        clips[2].speed = Speed::from_ppm(1_250_000);
        let ClipSource::Group(group) = &mut clips[2].source else {
            panic!("generated containing Group");
        };
        group.timeline.tracks[0].clips[0].source_in = Time(777);
        group.timeline.tracks[0].clips[0].source_len = Some(Time(999));
    });
    let original = fixture.app.root_project().clone();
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
    let mut initial = request(1);
    initial.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 2,
    };
    let first = exchange(&mut fixture, &send, &replies, initial.clone());
    assert_eq!(page(&first).clip_count, U64(3));
    assert_eq!(page(&first).next_clip_offset, Some(U64(2)));
    assert_eq!(
        page(&first).clips[0].source_clock,
        Some(ClipSourceClock {
            source_in: I64(9_007_199_254_740_993),
            source_len: ClipSourceLength::Ticks(I64(0)),
            speed_ppm: U64(2_000_000),
        })
    );
    assert_eq!(
        page(&first).clips[1].source_clock,
        Some(ClipSourceClock {
            source_in: I64(-17),
            source_len: ClipSourceLength::None,
            speed_ppm: U64(0),
        })
    );
    let mut next = request(2);
    next.document = Some(page(&first).document.clone());
    next.command = Command::Inspect {
        clip_offset: U64(2),
        marker_offset: U64(0),
        limit: 2,
    };
    let second = exchange(&mut fixture, &send, &replies, next);
    assert_eq!(page(&second).clips.len(), 1);
    assert_eq!(page(&second).next_clip_offset, None);
    assert_eq!(
        page(&second).clips[0].source_clock,
        Some(ClipSourceClock {
            source_in: I64(-29),
            source_len: ClipSourceLength::Ticks(I64(-7)),
            speed_ppm: U64(1_250_000),
        }),
        "a Group reports its containing clip clock, never its child's777/999 values"
    );
    assert_eq!(fixture.app.root_project(), &original);

    // Explicit raw fixture observation, not an ordinary edit of deliberately
    // unvalidated saved clocks. Revision advances without a new history entry.
    fixture.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source_in = Time(-9_007_199_254_740_993);
        clip.speed = Speed::from_ppm(1_234_567);
    });
    assert_eq!(
        exchange(&mut fixture, &send, &replies, initial),
        first,
        "an exact retry keeps the earlier saved clock without new read/history work"
    );
    let mut fresh = request(3);
    fresh.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let fresh = exchange(&mut fixture, &send, &replies, fresh);
    assert_eq!(
        page(&fresh).clips[0].source_clock,
        Some(ClipSourceClock {
            source_in: I64(-9_007_199_254_740_993),
            source_len: ClipSourceLength::Ticks(I64(0)),
            speed_ppm: U64(1_234_567),
        })
    );
    let wire = serde_json::to_value(&fresh).unwrap();
    assert_eq!(
        wire["result"]["Ok"]["clips"][0]["source_clock"]["speed_ppm"],
        "1234567"
    );
    assert_eq!(
        wire["result"]["Ok"]["clips"][0]["source_clock"]["source_len"],
        "0"
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert!(!fixture.app.transcription_review.is_busy());
    fixture.close();
}
