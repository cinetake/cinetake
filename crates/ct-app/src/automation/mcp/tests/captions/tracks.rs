//! Real authenticated Client -> MCP -> UI dispatch; no source or device work.
use super::*;
use crate::automation::protocol::{Inspection, TracksInspection};
use ct_model::{Clip, ClipSource, Group, Timeline, TrackId};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    let before = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    let focus = fixture.app.doc.editor.path().to_vec();
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    send.send(lines(&[call(100, request)])).unwrap();
    let reply = typed(&answer(fixture, replies));
    assert_eq!(fixture.app.root_project(), &before);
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
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(fixture.app.state.playhead, playhead);
    assert_eq!(fixture.app.state.timeline.range, range);
    reply
}
fn bootstrap(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(info) = reply.result.as_ref().unwrap() else {
        panic!("existing Inspect bootstrap expected")
    };
    info
}
fn page(reply: &Reply) -> &TracksInspection {
    let Outcome::TracksInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("focused track page expected")
    };
    inspection
}

#[test]
fn actual_mcp_track_pages_read_busy_locked_current_focus_with_fresh_refs_and_no_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let mut group_id = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        project.timeline.tracks[0].id = TrackId(9_007_199_254_740_993);
        project.timeline.tracks[0].name = None;
        project.timeline.tracks[0].muted = true;
        project.timeline.tracks[1].name = Some("Outer group owner".into());
        let mut child = Timeline::with_tracks(2);
        child.tracks[0].id = TrackId(77);
        child.tracks[0].name = Some("Child literal <name> 界".into());
        child.tracks[0].locked = true;
        child.tracks[1].id = TrackId(88);
        child.tracks[1].name = Some(String::new());
        child.tracks[1].hidden = true;
        child.tracks[1].muted = true;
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let schema = answer(&mut fixture, &replies);
    let fields =
        &schema["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"];
    assert!(
        fields["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_tracks"))
    );
    assert_eq!(fields["offset"]["type"], "string");
    assert_eq!(
        (
            fields["limit"]["minimum"].as_u64(),
            fields["limit"]["maximum"].as_u64()
        ),
        (Some(1), Some(64))
    );
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let root = exchange(&mut fixture, &send, &replies, &inspect);
    let root_ref = bootstrap(&root).document.clone();
    let mut tracks = request(2);
    tracks.document = Some(root_ref.clone());
    tracks.command = Command::InspectTracks {
        offset: U64(0),
        limit: 1,
    };
    let first = exchange(&mut fixture, &send, &replies, &tracks);
    assert_eq!(page(&first).track_count, U64(2));
    assert_eq!(page(&first).tracks[0].id, U64(9_007_199_254_740_993));
    assert_eq!(page(&first).tracks[0].track_index, U64(0));
    assert_eq!(page(&first).tracks[0].name, None);
    assert_eq!(page(&first).tracks[0].clip_count, U64(1));
    assert_eq!(page(&first).next_offset, Some(U64(1)));
    assert!(fixture.app.doc.editor.focus(vec![group]));
    fixture
        .app
        .reopen_live_edit(None, "Read cannot finish nested human edit");
    let mut stale = tracks.clone();
    stale.sequence = U64(3);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let mut focused = inspect.clone();
    focused.sequence = U64(4);
    let focused = exchange(&mut fixture, &send, &replies, &focused);
    assert!(bootstrap(&focused).scope_locked && bootstrap(&focused).busy);
    let child_ref = bootstrap(&focused).document.clone();
    assert_eq!(child_ref.focus, vec![U64(group.0)]);
    let mut child = tracks.clone();
    child.sequence = U64(5);
    child.document = Some(child_ref.clone());
    let child_first = exchange(&mut fixture, &send, &replies, &child);
    assert_eq!(page(&child_first).track_count, U64(2));
    assert_eq!(page(&child_first).tracks[0].id, U64(77));
    assert_eq!(
        page(&child_first).tracks[0].name,
        Some("Child literal <name> 界".into())
    );
    assert!(page(&child_first).tracks[0].locked);
    let mut tail = child.clone();
    tail.sequence = U64(6);
    tail.command = Command::InspectTracks {
        offset: U64(1),
        limit: 64,
    };
    let tail = exchange(&mut fixture, &send, &replies, &tail);
    assert_eq!(page(&tail).tracks[0].id, U64(88));
    assert_eq!(page(&tail).tracks[0].track_index, U64(1));
    assert_eq!(page(&tail).tracks[0].name, Some(String::new()));
    assert!(
        !page(&tail).tracks[0].locked,
        "flags are exact stored track metadata, not inherited UI locks"
    );
    assert!(page(&tail).tracks[0].hidden && page(&tail).tracks[0].muted);
    assert_eq!(page(&tail).next_offset, None);
    assert!(fixture.app.has_open_live_edit());
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &tracks),
        first,
        "exact old sequence replays its original focused-root page"
    );
    let mut invalid = child.clone();
    invalid.sequence = U64(7);
    invalid.command = Command::InspectTracks {
        offset: U64(0),
        limit: 65,
    };
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &invalid)
            .result
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    fixture.app.finish_live_edit();
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}

#[path = "tracks/gain.rs"]
mod gain;

#[path = "tracks/camera.rs"]
mod camera;

#[path = "tracks/frame_rate.rs"]
mod frame_rate;
