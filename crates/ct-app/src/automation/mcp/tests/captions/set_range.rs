//! Exact range view controls through the actual authenticated MCP route.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, I64, Inspection, InspectionRange, InspectionView};

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: &DocumentRef, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = Some(document.clone());
    req.command = command;
    req
}
fn changed(reply: &Reply, range: Option<InspectionRange>, changed: bool) -> DocumentRef {
    let Outcome::RangeChanged {
        document,
        range: actual,
        changed: actual_changed,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual range result expected");
    };
    assert_eq!(*actual, range);
    assert_eq!(*actual_changed, changed);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    range: Option<InspectionRange>,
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
            playhead: I64((Time::from_millis(333) + Time(7)).0),
            range
        })
    );
    page
}

#[test]
fn actual_mcp_set_clear_range_exact_end_noop_retry_and_invalid_old_range_recovery() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Range history witness", |project| {
            project
                .timeline
                .add_marker(Time::from_millis(700), "Retained marker");
            Ok(())
        })
        .unwrap();
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    assert!(!f.app.player.is_playing());
    f.app.set_selection(vec![f.clip]);
    f.app.state.timeline.range = None;
    let before = f.app.root_project().clone();
    let old_history = history(&f);
    let selection = f.app.state.selection.clone();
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
    let page = inspect(&mut f, &send, &replies, &mut sequence, None);
    let start = Time::from_millis(500) + Time(7);
    let end = Time::from_millis(2000);
    let expected = Some(InspectionRange {
        start: I64(start.0),
        end: I64(end.0),
    });
    let command = Command::SetRange {
        start: I64(start.0),
        end: I64(end.0),
    };
    let set = req(&mut sequence, &page.document, command.clone());
    let set_reply = exchange(&mut f, &send, &replies, &set);
    let document = changed(&set_reply, expected, true);
    assert_eq!(f.app.state.timeline.range, Some((start, end)));
    let noop = req(&mut sequence, &document, command);
    let document = changed(&exchange(&mut f, &send, &replies, &noop), expected, false);
    let page = inspect(&mut f, &send, &replies, &mut sequence, expected);
    assert_eq!(page.document, document);
    let clear = req(&mut sequence, &page.document, Command::ClearRange {});
    let document = changed(&exchange(&mut f, &send, &replies, &clear), None, true);
    assert_eq!(f.app.state.timeline.range, None);
    let noop = req(&mut sequence, &document, Command::ClearRange {});
    changed(&exchange(&mut f, &send, &replies, &noop), None, false);
    assert_eq!(
        exchange(&mut f, &send, &replies, &set),
        set_reply,
        "old SetRange retry returns its receipt without reviving a cleared range"
    );
    assert_eq!(f.app.state.timeline.range, None);
    inspect(&mut f, &send, &replies, &mut sequence, None);
    // A raw legacy UI range may be invalid without changing document revision.
    // Explicit Clear is recovery, not admission of these values for SetRange.
    f.app.state.timeline.range = Some((Time(9), Time(-4)));
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        Some(InspectionRange {
            start: I64(9),
            end: I64(-4),
        }),
    );
    let recovery = req(&mut sequence, &page.document, Command::ClearRange {});
    changed(&exchange(&mut f, &send, &replies, &recovery), None, true);
    inspect(&mut f, &send, &replies, &mut sequence, None);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), old_history);
    assert_eq!(f.app.state.selection, selection);
    assert_eq!(f.app.player.position(), position);
    assert_eq!(f.app.state.playhead, position);
    assert!(!f.app.player.is_playing());
    assert!(f.app.state.preview_time.is_none());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
