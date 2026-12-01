//! Existing edit-link behavior through the actual authenticated MCP route.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipSyncGroupId, DocumentRef, Edit, EditResult, I64};
use ct_model::{Clip, ClipSource, EditLinkId, Project};

fn fixture_clip_mut(
    timeline: &mut ct_model::Timeline,
    id: ct_model::ClipId,
) -> Option<&mut ct_model::Clip> {
    timeline
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
        .find(|clip| clip.id == id)
}

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn linked(reply: &Reply, clips: &[U64], changed: bool) -> (DocumentRef, U64) {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual edit-link result expected");
    };
    assert_eq!(*actual, changed);
    let [
        EditResult::LinkClips {
            link,
            clips: affected,
        },
    ] = operations.as_slice()
    else {
        panic!("one link result expected");
    };
    assert_eq!(affected, clips);
    assert_ne!(link.0, 0);
    (document.clone(), *link)
}
fn unlinked(reply: &Reply, clips: &[U64], changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual unlink result expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![EditResult::UnlinkClips {
            clips: clips.to_vec()
        }]
    );
    document.clone()
}
fn changed_history(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one ordinary history step expected");
    };
    document
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    clips: &[U64],
    link: Option<U64>,
    disabled: bool,
) -> DocumentRef {
    let before = f.app.root_project().clone();
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(page.clips.len(), 2);
    for id in clips {
        let row = page.clips.iter().find(|row| row.id == *id).unwrap();
        let raw = row.sync_identity.as_ref().unwrap();
        assert_eq!(raw.sync_group, ClipSyncGroupId::None);
        assert_eq!(
            raw.edit_link,
            Some(link.map_or(ClipSyncGroupId::None, ClipSyncGroupId::Id))
        );
        assert_eq!(raw.auto_sync_disabled, Some(disabled));
    }
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(
        history(f),
        state,
        "Inspect observes saved fields without edits"
    );
    page.document
}

#[test]
fn actual_mcp_link_unlink_clips_raw_inspect_follow_move_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let second = f
        .app
        .edit("Generated independent Color pair", |project| {
            project.timeline.add_track(1);
            project
                .timeline
                .add_marker(Time::from_millis(250), "Retained lane marker");
            project.timeline.tracks[0].clips[0].audio.volume.value = 0.75;
            project.timeline.insert_clip(
                1,
                Clip::new(
                    Time::from_millis(500),
                    Time::from_millis(1000),
                    ClipSource::Color([80, 100, 140, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    let first = f.clip;
    let ids = [U64(first.0), U64(second.0)];
    f.app.set_selection(vec![first, second]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1800)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let before_history = history(&f);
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
    let document = inspect(&mut f, &send, &replies, &mut sequence, &ids, None, false);
    assert_eq!(history(&f), before_history);
    let link_command = Command::EditBatch {
        operations: vec![Edit::LinkClips {
            clips: ids.to_vec(),
        }],
    };
    let link_request = req(&mut sequence, Some(&document), link_command.clone());
    let link_reply = exchange(&mut f, &send, &replies, &link_request);
    let (document, link) = linked(&link_reply, &ids, true);
    let mut expected = before.clone();
    // The ordinary shared allocator may advance only for the returned link ID.
    // No model linking implementation is called to construct this reference.
    assert_eq!(expected.timeline.new_clip_id().0, link.0);
    for id in [first, second] {
        let clip = fixture_clip_mut(&mut expected.timeline, id).unwrap();
        clip.edit_link = Some(EditLinkId(link.0));
        clip.auto_sync_disabled = false;
    }
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only explicit link fields and its allocation change"
    );
    let linked_history = history(&f);
    let noop = req(&mut sequence, Some(&document), link_command);
    assert_eq!(
        linked(&exchange(&mut f, &send, &replies, &noop), &ids, false).1,
        link
    );
    assert_eq!(history(&f), linked_history);
    let document = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &ids,
        Some(link),
        false,
    );
    // Existing MoveClips expands one requested member through the saved edit link.
    let delta = Time::from_millis(250);
    let move_request = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::MoveClips {
                clips: vec![ids[0]],
                delta: I64(delta.0),
            }],
        },
    );
    let move_reply = exchange(&mut f, &send, &replies, &move_request);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = move_reply.result.unwrap()
    else {
        panic!("linked pair must follow an ordinary move");
    };
    assert_eq!(
        operations,
        vec![EditResult::MoveClips {
            clips: ids.to_vec()
        }]
    );
    let mut moved = expected.clone();
    for id in [first, second] {
        fixture_clip_mut(&mut moved.timeline, id).unwrap().start += delta;
    }
    assert_eq!(f.app.root_project(), &moved);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), linked_history.1);
    let unlink_command = Command::EditBatch {
        operations: vec![Edit::UnlinkClips {
            clips: vec![ids[0]],
        }],
    };
    let unlink_request = req(&mut sequence, Some(&document), unlink_command.clone());
    let unlink_reply = exchange(&mut f, &send, &replies, &unlink_request);
    let document = unlinked(&unlink_reply, &ids, true);
    let mut independent = expected.clone();
    for id in [first, second] {
        let clip = fixture_clip_mut(&mut independent.timeline, id).unwrap();
        clip.edit_link = None;
        clip.auto_sync_disabled = true;
    }
    assert_eq!(
        f.app.root_project(),
        &independent,
        "unlink never moves or rewrites source clocks"
    );
    let independent_history = history(&f);
    let noop = req(&mut sequence, Some(&document), unlink_command);
    unlinked(&exchange(&mut f, &send, &replies, &noop), &ids[..1], false);
    assert_eq!(history(&f), independent_history);
    assert_eq!(
        exchange(&mut f, &send, &replies, &link_request),
        link_reply,
        "old link retry must not relink independently unlinked clips"
    );
    assert_eq!(f.app.root_project(), &independent);
    assert_eq!(history(&f), independent_history);
    let document = inspect(&mut f, &send, &replies, &mut sequence, &ids, None, true);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), linked_history.1);
    let restored_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &unlink_request),
        unlink_reply,
        "old unlink retry must not unlink an Undo-restored relationship"
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), restored_history);
    inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &ids,
        Some(link),
        false,
    );
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    let document = changed_history(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &independent);
    inspect(&mut f, &send, &replies, &mut sequence, &ids, None, true);
    let destination = f.path("explicit-clip-links.ctproj");
    crate::automation::grant_save(&mut f.app, destination.clone());
    let grants = req(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("explicit owned save grant expected");
    };
    let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(&mut f, &send, &replies, &save).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(Project::load(&destination).unwrap(), independent);
    assert_eq!(
        crate::document::Document::open(&destination)
            .unwrap()
            .root_project(),
        &independent
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert!(!f.app.player.is_playing());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
