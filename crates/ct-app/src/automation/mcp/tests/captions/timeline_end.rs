//! Authenticated inspect keeps the focused saved end independent of UI policy.
use super::*;
use crate::automation::protocol::{I64, Inspection, TimelineEndInfo};
use ct_model::{Clip, ClipSource, Group, Timeline};

fn read(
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
    let focus = fixture.app.doc.editor.path().to_vec();
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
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
    assert_eq!(fixture.app.doc.editor.path(), focus);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    reply
}

fn info(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(info) = reply.result.as_ref().unwrap() else {
        panic!("ordinary focused inspection expected");
    };
    info
}

#[test]
fn actual_mcp_timeline_end_root_child_busy_locked_refs_retry_and_history_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let mut group = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(3000),
                    ClipSource::Color([40, 80, 120, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        child.captions.add(
            Time::from_millis(3000),
            Time::from_millis(4000),
            "Child ending".into(),
        );
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::from_millis(5000),
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::from_millis(1000),
                        Some(Time::from_millis(4000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].locked = true;
        project.timeline.captions.add(
            Time::from_millis(7000),
            Time::from_millis(8000),
            "Root ending".into(),
        );
        project
            .timeline
            .add_marker(Time::from_millis(12000), "Marker is not content end");
    });
    let group = group.unwrap();
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(500), Time::from_millis(1500)));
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
        limit: 1,
    };
    let root = read(&mut fixture, &send, &replies, &inspect);
    assert_eq!(
        info(&root).timeline_end,
        Some(TimelineEndInfo::Known {
            time: I64(Time::from_millis(8000).ticks())
        })
    );
    assert_eq!(info(&root).clip_count, U64(2));
    assert!(info(&root).next_clip_offset.is_some());
    assert!(fixture.app.doc.editor.focus(vec![group]));
    fixture
        .app
        .reopen_live_edit(None, "Inspect cannot finish focused human typing");
    let mut stale = inspect.clone();
    stale.sequence = U64(2);
    stale.document = Some(info(&root).document.clone());
    assert_eq!(
        read(&mut fixture, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let mut focused = inspect.clone();
    focused.sequence = U64(3);
    let child = read(&mut fixture, &send, &replies, &focused);
    assert_eq!(info(&child).document.focus, vec![U64(group.0)]);
    assert!(info(&child).scope_locked && info(&child).busy);
    assert_eq!(
        info(&child).timeline_end,
        Some(TimelineEndInfo::Known {
            time: I64(Time::from_millis(4000).ticks())
        })
    );
    assert_eq!(
        read(&mut fixture, &send, &replies, &inspect),
        root,
        "an exact retry retains the original root page and end"
    );
    focused.sequence = U64(4);
    focused.document = Some(info(&child).document.clone());
    let current = read(&mut fixture, &send, &replies, &focused);
    assert_eq!(info(&current).timeline_end, info(&child).timeline_end);
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit();
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
