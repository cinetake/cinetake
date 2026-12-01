//! Exact paused seeks through authenticated MCP, the actual player and normal frames.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, I64, Inspection, InspectionRange, InspectionView};
use ct_model::{Clip, ClipSource};

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: &DocumentRef, time: Time) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = Some(document.clone());
    req.command = Command::Seek { time: I64(time.0) };
    req
}
fn seeked(reply: &Reply, time: Time, changed: bool) -> DocumentRef {
    let Outcome::Seeked {
        document,
        time: actual,
        changed: actual_changed,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual seek result expected");
    };
    assert_eq!(*actual, I64(time.0));
    assert_eq!(*actual_changed, changed);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    time: Time,
) -> Inspection {
    let project = f.app.root_project().clone();
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), state);
    assert_eq!(
        page.view,
        Some(InspectionView {
            playhead: I64(time.0),
            range: Some(InspectionRange {
                start: I64(Time::from_millis(200).0),
                end: I64(Time::from_millis(1500).0)
            })
        })
    );
    page
}
fn player_frame(f: &Fixture, time: Time, color: [u8; 4]) {
    assert!(!f.app.player.is_playing());
    assert_eq!(f.app.player.position(), time);
    assert_eq!(f.app.state.playhead, time);
    let frame = ct_engine::export::render_frame(
        f.app.root_project(),
        f.app.player.position(),
        [32, 24],
        None,
    )
    .unwrap();
    assert_eq!(frame.len(), 32 * 24 * 4);
    let at = (12 * 32 + 16) * 4;
    let actual = &frame[at..at + 4];
    assert!(
        actual.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 1),
        "actual paused player frame:{actual:?} versus{color:?}"
    );
}

#[test]
fn actual_mcp_paused_seek_exact_ticks_boundary_player_view_noop_retry_and_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let red = [220, 40, 60, 255];
    let blue = [30, 80, 220, 255];
    f.app
        .edit("Generated exact color boundary", |project| {
            project.settings.canvas = [32, 24];
            project.settings.background = [16, 24, 40, 255];
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.source = ClipSource::Color(red);
            clip.duration = Time::from_millis(1000);
            project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_millis(1000),
                    Time::from_millis(1000),
                    ClipSource::Color(blue),
                    Time::ZERO,
                    None,
                ),
            )?;
            project
                .timeline
                .add_marker(Time::from_millis(700), "Retained marker");
            Ok(())
        })
        .unwrap();
    assert!(!f.app.player.is_playing());
    f.app.set_selection(vec![f.clip]);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1500)));
    let selection = f.app.state.selection.clone();
    let range = f.app.state.timeline.range;
    let before = f.app.root_project().clone();
    let old_history = history(&f);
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
    let initial = inspect(&mut f, &send, &replies, &mut sequence, Time::ZERO);
    let half = Time::from_millis(500) + Time(7);
    let first = req(&mut sequence, &initial.document, half);
    let first_reply = exchange(&mut f, &send, &replies, &first);
    seeked(&first_reply, half, true);
    player_frame(&f, half, red);
    let page = inspect(&mut f, &send, &replies, &mut sequence, half);
    let noop = req(&mut sequence, &page.document, half);
    let document = seeked(&exchange(&mut f, &send, &replies, &noop), half, false);
    player_frame(&f, half, red);
    let boundary = Time::from_millis(1000);
    let second = req(&mut sequence, &document, boundary);
    let reply = exchange(&mut f, &send, &replies, &second);
    seeked(&reply, boundary, true);
    player_frame(&f, boundary, blue);
    assert_eq!(
        exchange(&mut f, &send, &replies, &first),
        first_reply,
        "old exact retry retains its original receipt"
    );
    player_frame(&f, boundary, blue);
    let page = inspect(&mut f, &send, &replies, &mut sequence, boundary);
    assert_eq!(page.view.as_ref().unwrap().playhead, I64(boundary.0));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), old_history);
    assert_eq!(f.app.state.selection, selection);
    assert_eq!(f.app.state.timeline.range, range);
    assert!(f.app.state.preview_time.is_none());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
