//! Exact current editor-grid observation through the real authenticated MCP loop.
use super::*;
use crate::automation::protocol::FrameRateInfo;

fn rate(num: u64, den: u64) -> Option<FrameRateInfo> {
    Some(FrameRateInfo {
        num: U64(num),
        den: U64(den),
    })
}

#[test]
fn actual_mcp_frame_rate_rational_focus_retry_and_raw_zero_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let mut group = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.settings.frame_rate.num = 30_000;
        project.settings.frame_rate.den = 1001;
        project.settings.canvas = [640, 360];
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([30, 50, 70, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut nested = Group::new(child);
        nested.canvas = Some([240, 160]);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(nested)),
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
    assert_eq!(bootstrap(&root).frame_rate, rate(30_000, 1001));
    assert_eq!(bootstrap(&root).canvas, [640, 360]);
    let mut empty = inspect.clone();
    empty.sequence = U64(2);
    empty.document = Some(bootstrap(&root).document.clone());
    empty.command = Command::Inspect {
        clip_offset: U64(u64::MAX),
        marker_offset: U64(u64::MAX),
        limit: 1,
    };
    let empty = exchange(&mut fixture, &send, &replies, &empty);
    assert!(bootstrap(&empty).clips.is_empty() && bootstrap(&empty).markers.is_empty());
    assert_eq!(
        bootstrap(&empty).frame_rate,
        rate(30_000, 1001),
        "even empty bounded pages expose the current editor rate"
    );
    assert!(fixture.app.doc.editor.focus(vec![group]));
    fixture
        .app
        .reopen_live_edit(None, "Frame-rate observation cannot finish human typing");
    let mut tracks = request(3);
    tracks.document = Some(bootstrap(&root).document.clone());
    tracks.command = Command::InspectTracks {
        offset: U64(0),
        limit: 1,
    };
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &tracks)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let mut focused = inspect.clone();
    focused.sequence = U64(4);
    let focused = exchange(&mut fixture, &send, &replies, &focused);
    assert_eq!(bootstrap(&focused).frame_rate, rate(30_000, 1001));
    assert_eq!(
        bootstrap(&focused).canvas,
        [240, 160],
        "existing focused canvas is not rewritten or duplicated by this summary"
    );
    assert!(bootstrap(&focused).busy && bootstrap(&focused).scope_locked);
    assert_eq!(bootstrap(&focused).document.focus, vec![U64(group.0)]);
    tracks.sequence = U64(5);
    tracks.document = Some(bootstrap(&focused).document.clone());
    assert!(
        exchange(&mut fixture, &send, &replies, &tracks)
            .result
            .is_ok(),
        "the returned current ref remains valid for existing bounded reads"
    );
    // Generated raw metadata only, not a frame-rate edit API or source-media FPS.
    fixture.app.doc.editor.apply_root_untracked(|project| {
        project.settings.frame_rate.num = 60_000;
        project.settings.frame_rate.den = 2002;
    });
    let mut raw = inspect.clone();
    raw.sequence = U64(6);
    let unreduced = exchange(&mut fixture, &send, &replies, &raw);
    assert_eq!(
        bootstrap(&unreduced).frame_rate,
        rate(60_000, 2002),
        "never reduce a stored rational or round to nominal30FPS"
    );
    fixture.app.doc.editor.apply_root_untracked(|project| {
        project.settings.frame_rate.num = 0;
        project.settings.frame_rate.den = 0;
    });
    raw.sequence = U64(7);
    let zero = exchange(&mut fixture, &send, &replies, &raw);
    assert_eq!(
        bootstrap(&zero).frame_rate,
        rate(0, 0),
        "raw zero observation is not a validity or usable-clock claim"
    );
    assert_eq!(bootstrap(&zero).canvas, [240, 160]);
    tracks.sequence = U64(8);
    tracks.document = Some(bootstrap(&zero).document.clone());
    assert!(
        exchange(&mut fixture, &send, &replies, &tracks)
            .result
            .is_ok()
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &inspect),
        root,
        "identical old sequence retains its original rational receipt"
    );
    assert_eq!(
        (
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    assert!(fixture.app.has_open_live_edit());
    // Restore only generated fixture observations before ordinary teardown.
    fixture.app.doc.editor.apply_root_untracked(|project| {
        project.settings.frame_rate.num = 30_000;
        project.settings.frame_rate.den = 1001;
    });
    assert_eq!(fixture.app.root_project(), &original);
    fixture.app.finish_live_edit();
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
