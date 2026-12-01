//! Real bounded raw sync readback, not partner expansion or an edit permission.
use super::*;
use crate::automation::protocol::{ClipSyncGroupId, ClipSyncIdentity, Inspection};
use ct_model::{Clip, ClipSource, Group, SyncGroupId, Timeline};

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
        panic!("ordinary focused Inspect expected");
    };
    info
}

fn identity(value: ClipSyncGroupId, auto_sync_disabled: bool) -> Option<ClipSyncIdentity> {
    Some(ClipSyncIdentity {
        sync_group: value,
        edit_link: Some(ClipSyncGroupId::None),
        auto_sync_disabled: Some(auto_sync_disabled),
    })
}

#[test]
fn actual_mcp_sync_identity_pages_focus_roundtrip_retry_and_history_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let mut group = None;
    let mut child_id = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_millis(2000),
                    Time::from_millis(2000),
                    ClipSource::Color([40, 60, 80, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(1);
        child_id = Some(
            child
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(3000),
                        ClipSource::Color([20, 80, 140, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(3000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(3000)),
                    ),
                )
                .unwrap(),
        );
        // Deliberate saved-field observations after ordinary fixture insertion.
        // No further model allocation or accepted sync-edit claim is involved.
        project.timeline.tracks[0].clips[0].sync_group = None;
        project.timeline.tracks[0].clips[1].sync_group = Some(SyncGroupId(0));
        project.timeline.tracks[0].clips[1].auto_sync_disabled = true;
        let wrapper = &mut project.timeline.tracks[1].clips[0];
        wrapper.sync_group = Some(SyncGroupId(u64::MAX));
        let ClipSource::Group(child) = &mut wrapper.source else {
            panic!("generated Group");
        };
        child.timeline.tracks[0].clips[0].sync_group = Some(SyncGroupId(77));
        project.timeline.tracks[1].locked = true;
    });
    let group = group.unwrap();
    let child_id = child_id.unwrap();
    fixture.app.state.selection = vec![fixture.clip];
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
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
    let first = read(&mut fixture, &send, &replies, &inspect);
    assert_eq!(info(&first).clip_count, U64(3));
    assert_eq!(info(&first).clips.len(), 1);
    assert_eq!(info(&first).next_clip_offset, Some(U64(1)));
    assert_eq!(
        info(&first).clips[0].sync_identity,
        identity(ClipSyncGroupId::None, false)
    );
    let mut second = inspect.clone();
    second.sequence = U64(2);
    second.document = Some(info(&first).document.clone());
    second.command = Command::Inspect {
        clip_offset: U64(1),
        marker_offset: U64(0),
        limit: 1,
    };
    let second = read(&mut fixture, &send, &replies, &second);
    assert_eq!(
        info(&second).clips[0].sync_identity,
        identity(ClipSyncGroupId::Id(U64(0)), true)
    );
    assert_eq!(info(&second).next_clip_offset, Some(U64(2)));
    let mut tail = inspect.clone();
    tail.sequence = U64(3);
    tail.document = Some(info(&first).document.clone());
    tail.command = Command::Inspect {
        clip_offset: U64(2),
        marker_offset: U64(0),
        limit: 1,
    };
    let tail = read(&mut fixture, &send, &replies, &tail);
    assert_eq!(info(&tail).clips[0].id, U64(group.0));
    assert!(info(&tail).clips[0].locked);
    assert_eq!(
        info(&tail).clips[0].sync_identity,
        identity(ClipSyncGroupId::Id(U64(u64::MAX)), false)
    );
    assert_eq!(info(&tail).next_clip_offset, None);

    assert!(fixture.app.doc.editor.focus(vec![group]));
    fixture.app.state.selection = vec![child_id];
    fixture
        .app
        .reopen_live_edit(None, "Sync reads retain focused human typing");
    let mut stale = inspect.clone();
    stale.sequence = U64(4);
    stale.document = Some(info(&first).document.clone());
    assert_eq!(
        read(&mut fixture, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let mut current = inspect.clone();
    current.sequence = U64(5);
    let child = read(&mut fixture, &send, &replies, &current);
    assert!(info(&child).busy && info(&child).scope_locked);
    assert_eq!(info(&child).document.focus, vec![U64(group.0)]);
    assert_eq!(info(&child).clip_count, U64(1));
    assert_eq!(
        info(&child).clips[0].sync_identity,
        identity(ClipSyncGroupId::Id(U64(77)), false)
    );
    assert_eq!(
        read(&mut fixture, &send, &replies, &inspect),
        first,
        "retry retains the original root page, not current child metadata"
    );
    current.sequence = U64(6);
    current.document = Some(info(&child).document.clone());
    let refreshed = read(&mut fixture, &send, &replies, &current);
    assert_eq!(
        info(&refreshed).clips[0].sync_identity,
        info(&child).clips[0].sync_identity
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit();
    assert!(fixture.app.doc.editor.focus(Vec::new()));
    fixture.app.state.selection = vec![fixture.clip];
    current.sequence = U64(7);
    current.document = None;
    current.command = Command::Inspect {
        clip_offset: U64(2),
        marker_offset: U64(0),
        limit: 1,
    };
    let root_again = read(&mut fixture, &send, &replies, &current);
    assert!(info(&root_again).document.focus.is_empty());
    assert_eq!(
        info(&root_again).clips[0].sync_identity,
        identity(ClipSyncGroupId::Id(U64(u64::MAX)), false)
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
