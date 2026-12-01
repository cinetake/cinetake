//! Raw stored follow/fixed flag only, using the real authenticated MCP route.
use super::*;

#[test]
fn actual_mcp_track_camera_pages_preserve_busy_locked_focus_retry_and_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let mut group = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        project.timeline.tracks[0].id = TrackId(9_007_199_254_740_993);
        project.timeline.tracks[0].camera_exempt = false;
        project.timeline.tracks[1].camera_exempt = true;
        let mut child = Timeline::with_tracks(2);
        child.tracks[0].id = TrackId(77);
        child.tracks[0].camera_exempt = false;
        child.tracks[1].id = TrackId(88);
        child.tracks[1].camera_exempt = true;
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
    });
    let group = group.unwrap();
    let original = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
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
    let root = exchange(&mut fixture, &send, &replies, &inspect);
    let mut tracks = request(2);
    tracks.document = Some(bootstrap(&root).document.clone());
    tracks.command = Command::InspectTracks {
        offset: U64(0),
        limit: 1,
    };
    let first = exchange(&mut fixture, &send, &replies, &tracks);
    assert_eq!(page(&first).tracks.len(), 1);
    assert_eq!(page(&first).tracks[0].id, U64(9_007_199_254_740_993));
    assert_eq!(page(&first).tracks[0].camera_exempt, Some(false));
    assert_eq!(page(&first).next_offset, Some(U64(1)));
    let mut tail = tracks.clone();
    tail.sequence = U64(3);
    tail.command = Command::InspectTracks {
        offset: U64(1),
        limit: 1,
    };
    let second = exchange(&mut fixture, &send, &replies, &tail);
    assert_eq!(page(&second).tracks.len(), 1);
    assert_eq!(page(&second).tracks[0].camera_exempt, Some(true));
    assert!(page(&second).tracks[0].locked);
    assert_eq!(page(&second).next_offset, None);
    assert!(fixture.app.doc.editor.focus(vec![group]));
    fixture
        .app
        .reopen_live_edit(None, "Camera metadata read cannot finish human typing");
    let mut stale = tracks.clone();
    stale.sequence = U64(4);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    inspect.sequence = U64(5);
    let focused = exchange(&mut fixture, &send, &replies, &inspect);
    assert!(bootstrap(&focused).busy && bootstrap(&focused).scope_locked);
    assert_eq!(bootstrap(&focused).document.focus, vec![U64(group.0)]);
    let mut child = request(6);
    child.document = Some(bootstrap(&focused).document.clone());
    child.command = Command::InspectTracks {
        offset: U64(0),
        limit: 1,
    };
    let child_first = exchange(&mut fixture, &send, &replies, &child);
    assert_eq!(page(&child_first).tracks.len(), 1);
    assert_eq!(page(&child_first).tracks[0].id, U64(77));
    assert_eq!(
        page(&child_first).tracks[0].camera_exempt,
        Some(false),
        "raw child value is not inherited from its fixed ancestor"
    );
    assert!(
        !page(&child_first).tracks[0].locked,
        "read reports raw flags, not inherited locks"
    );
    assert_eq!(page(&child_first).next_offset, Some(U64(1)));
    child.sequence = U64(7);
    child.command = Command::InspectTracks {
        offset: U64(1),
        limit: 1,
    };
    let child_tail = exchange(&mut fixture, &send, &replies, &child);
    assert_eq!(page(&child_tail).tracks[0].id, U64(88));
    assert_eq!(page(&child_tail).tracks[0].camera_exempt, Some(true));
    assert_eq!(page(&child_tail).next_offset, None);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &tracks),
        first,
        "exact old sequence replays its original bounded root page"
    );
    child.sequence = U64(8);
    child.command = Command::InspectTracks {
        offset: U64(u64::MAX),
        limit: 64,
    };
    let empty = exchange(&mut fixture, &send, &replies, &child);
    assert!(page(&empty).tracks.is_empty());
    assert_eq!(page(&empty).track_count, U64(2));
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(
        (
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    assert!(
        fixture.app.has_open_live_edit(),
        "every read leaves the human gesture open"
    );
    fixture.app.finish_live_edit(); // Explicit fixture teardown, never a read side effect.
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
