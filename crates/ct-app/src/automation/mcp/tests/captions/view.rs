//! Actual authenticated MCP inspection observes UI view metadata without controls.
use super::*;
use crate::automation::protocol::{I64, Inspection, InspectionRange, InspectionView};
use ct_model::{Clip, ClipSource, Group, Timeline};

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
        fixture.app.doc.editor.path().to_vec(),
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
        fixture.app.state.preview_time,
        fixture.app.has_open_live_edit(),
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
    assert_eq!(
        (
            fixture.app.doc.editor.path().to_vec(),
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range,
            fixture.app.state.preview_time,
            fixture.app.has_open_live_edit()
        ),
        ui
    );
    reply
}
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(info) = reply.result.as_ref().unwrap() else {
        panic!("Inspect bootstrap expected")
    };
    info
}
fn expected(playhead: i64, range: Option<(i64, i64)>) -> Option<InspectionView> {
    Some(InspectionView {
        playhead: I64(playhead),
        range: range.map(|(start, end)| InspectionRange {
            start: I64(start),
            end: I64(end),
        }),
    })
}

#[test]
fn actual_mcp_inspect_view_is_raw_current_focused_busy_read_only_and_retry_snapshot() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let mut group_id = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([70, 50, 30, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        group_id = Some(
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
    });
    let group = group_id.unwrap();
    for name in ["History one", "History two"] {
        fixture
            .app
            .doc
            .editor
            .apply_edit("Inspect history witness", |project| {
                project.timeline.tracks[0].name = Some(name.into());
                Ok::<_, ct_model::EditError>(())
            })
            .unwrap();
    }
    assert!(fixture.app.doc.editor.undo());
    assert!(fixture.app.doc.editor.can_undo() && fixture.app.doc.editor.can_redo());
    let original = fixture.app.root_project().clone();
    let undo = fixture.app.doc.editor.undo_id();
    let history = (
        undo,
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    fixture
        .app
        .reopen_live_edit(undo, "Inspection must not finish human typing");
    fixture.app.set_selection(vec![fixture.clip]);
    let root_time = Time::from_millis(700) + Time(7);
    let root_range = Some((Time::from_millis(500), Time::from_millis(900)));
    fixture.app.state.playhead = root_time;
    fixture.app.state.timeline.range = root_range;
    fixture.app.state.preview_time = Some(Time::from_millis(1500));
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
    let first = exchange(&mut fixture, &send, &replies, &inspect);
    assert!(page(&first).busy);
    assert_eq!(
        page(&first).view,
        expected(
            root_time.ticks(),
            root_range.map(|(a, b)| (a.ticks(), b.ticks()))
        )
    );
    assert_ne!(
        page(&first).view.unwrap().playhead.0,
        fixture.app.state.preview_time.unwrap().ticks(),
        "UI playhead is not shown_time/preview time"
    );
    let root_document = page(&first).document.clone();

    fixture.app.state.playhead = Time(i64::MIN);
    fixture.app.state.timeline.range = Some((Time(i64::MAX), Time(i64::MIN)));
    inspect.sequence = U64(2);
    let raw = exchange(&mut fixture, &send, &replies, &inspect);
    assert_eq!(
        page(&raw).document,
        root_document,
        "view movement alone has no model revision"
    );
    assert_eq!(
        page(&raw).view,
        expected(i64::MIN, Some((i64::MAX, i64::MIN))),
        "no normalization or range-order promise"
    );
    inspect.sequence = U64(1);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &inspect),
        first,
        "exact retry retains its original view snapshot"
    );
    fixture.app.state.playhead = Time(i64::MAX);
    fixture.app.state.timeline.range = None;
    inspect.sequence = U64(3);
    let raw = exchange(&mut fixture, &send, &replies, &inspect);
    assert_eq!(page(&raw).view, expected(i64::MAX, None));
    assert_eq!(page(&raw).document, root_document);

    // Normal group navigation owns its existing save/restore/clamp behavior.
    // The service only reports the actual current state after that navigation.
    fixture.app.state.playhead = root_time;
    fixture.app.state.timeline.range = root_range;
    fixture.app.finish_live_edit();
    crate::ui::groups::open(&mut fixture.app, group);
    assert_eq!(fixture.app.doc.editor.path(), &[group]);
    fixture.app.state.playhead = Time::from_millis(123) + Time(9);
    fixture.app.state.timeline.range = Some((Time(-5), Time(23)));
    let child_time = fixture.app.state.playhead;
    let current_undo = fixture.app.doc.editor.undo_id();
    fixture
        .app
        .reopen_live_edit(current_undo, "Locked local view remains readable");
    inspect.sequence = U64(4);
    let child = exchange(&mut fixture, &send, &replies, &inspect);
    assert!(page(&child).scope_locked && page(&child).busy);
    assert_eq!(page(&child).document.focus, vec![U64(group.0)]);
    assert_eq!(
        page(&child).view,
        expected(child_time.ticks(), Some((-5, 23)))
    );
    assert_ne!(page(&child).document, root_document);
    fixture.app.state.playhead = Time(-17);
    fixture.app.state.timeline.range = None;
    inspect.sequence = U64(5);
    let moved = exchange(&mut fixture, &send, &replies, &inspect);
    assert_eq!(page(&moved).view, expected(-17, None));
    assert_eq!(page(&moved).document, page(&child).document);
    fixture.app.finish_live_edit();
    crate::ui::groups::navigate(&mut fixture.app, Vec::new());
    inspect.sequence = U64(6);
    let restored = exchange(&mut fixture, &send, &replies, &inspect);
    assert!(page(&restored).document.focus.is_empty());
    assert_eq!(
        page(&restored).view,
        expected(
            root_time.ticks(),
            root_range.map(|(a, b)| (a.ticks(), b.ticks()))
        )
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(
        (
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty()
        ),
        history
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
