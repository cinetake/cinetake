//! One real MCP/pipe route for root and normally focused empty-track removal.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{Clip, ClipSource, Group, Timeline};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(fixture, replies))
}
fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut req = request(sequence);
    req.document = Some(document.clone());
    req.command = Command::EditBatch { operations };
    req
}
fn tracks(sequence: u64, document: &DocumentRef) -> Request {
    let mut req = request(sequence);
    req.document = Some(document.clone());
    req.command = Command::InspectTracks {
        offset: U64(0),
        limit: 64,
    };
    req
}
fn history(fixture: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    )
}
#[derive(Debug, PartialEq)]
struct UiSnapshot {
    selected: Vec<ct_model::ClipId>,
    focused_track: usize,
    playhead: Time,
    range: Option<(Time, Time)>,
    caption: Option<ct_model::captions::CaptionId>,
}
fn ui(fixture: &Fixture) -> UiSnapshot {
    UiSnapshot {
        selected: fixture.app.state.selection.clone(),
        focused_track: fixture.app.state.focused_track,
        playhead: fixture.app.state.playhead,
        range: fixture.app.state.timeline.range,
        caption: fixture.app.state.timeline.captions.selected,
    }
}

#[test]
fn actual_mcp_remove_empty_track_strict_retry_atomic_undo_reopen_and_normal_group_navigation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    let nonempty = fixture.app.root_project().timeline.tracks[0].id;
    let mut root_empty = None;
    let mut child_empty = None;
    let mut child_clip = None;
    let mut group = None;
    let mut locked = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        root_empty = Some(project.timeline.add_track(project.timeline.tracks.len()));
        let group_track = project.timeline.tracks.len();
        project.timeline.add_track(group_track);
        let mut child = Timeline::with_tracks(2);
        child_empty = Some(child.tracks[1].id);
        child_clip = Some(
            child
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Color([60, 80, 100, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        child.captions.add(
            Time::from_millis(200),
            Time::from_millis(700),
            "Retained nested cue".into(),
        );
        group = Some(
            project
                .timeline
                .insert_clip(
                    group_track,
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
        let locked_id = project.timeline.add_track(project.timeline.tracks.len());
        locked = Some(locked_id);
        project.timeline.tracks.last_mut().unwrap().locked = true;
        let cue = project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900),
            "Retained manual lane".into(),
        );
        let cue = project.timeline.captions.cue_mut(cue).unwrap();
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    });
    let root_empty = root_empty.unwrap();
    let child_empty = child_empty.unwrap();
    let child_clip = child_clip.unwrap();
    let group = group.unwrap();
    let locked = locked.unwrap();
    fixture.app.set_selection(vec![first]);
    fixture.app.state.focused_track = 0;
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let original = fixture.app.root_project().clone();
    let original_history = history(&fixture);
    let original_ui = ui(&fixture);
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    let exchanges = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&exchanges);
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
                |request| {
                    observed.fetch_add(1, Ordering::SeqCst);
                    client.exchange(request)
                },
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
    let tools = answer(&mut fixture, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    assert!(
        schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("remove_track"))
    );
    let condition = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "remove_track")
        .unwrap();
    assert_eq!(condition["then"]["required"], json!(["edit", "track"]));
    assert_eq!(condition["then"]["additionalProperties"], false);
    assert_eq!(condition["then"]["properties"]["track"]["type"], "string");
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("root reference expected")
    };
    for operation in [
        json!({"edit":"remove_track"}),
        json!({"edit":"remove_track","track":null}),
        json!({"edit":"remove_track","track":1}),
        json!({"edit":"remove_track","track":"01"}),
        json!({"edit":"remove_track","track":root_empty.0.to_string(),"index":1}),
    ] {
        let mut malformed = call(
            101,
            &edit(
                2,
                &initial.document,
                vec![Edit::RemoveTrack {
                    track: U64(root_empty.0),
                }],
            ),
        );
        malformed["params"]["arguments"]["command"]["operations"][0] = operation;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut fixture, &replies)["error"]["code"], -32602);
        assert_eq!(
            exchanges.load(Ordering::SeqCst),
            1,
            "invalid typed arguments do not consume sequence2 or reach the pipe"
        );
        assert_eq!(fixture.app.root_project(), &original);
        assert_eq!(history(&fixture), original_history);
        assert_eq!(ui(&fixture), original_ui);
    }
    let remove = edit(
        2,
        &initial.document,
        vec![Edit::RemoveTrack {
            track: U64(root_empty.0),
        }],
    );
    let removed = exchange(&mut fixture, &send, &replies, remove.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = removed.result.as_ref().unwrap()
    else {
        panic!("one empty root track removed")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![EditResult::RemoveTrack {
            track: U64(root_empty.0)
        }]
    );
    let mut expected = original.clone();
    let index = expected.timeline.track_index(root_empty).unwrap();
    expected.timeline.tracks.remove(index);
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "exact saved row-vector removal without other content changes"
    );
    assert_eq!(ui(&fixture), original_ui);
    let changed_history = history(&fixture);
    assert_ne!(changed_history.1, original_history.1);
    let Outcome::TracksInfo { inspection: page } =
        exchange(&mut fixture, &send, &replies, tracks(3, &document))
            .result
            .unwrap()
    else {
        panic!("root tracks after removal")
    };
    assert_eq!(page.track_count, U64(3));
    assert!(page.tracks.iter().all(|row| row.id != U64(root_empty.0)));
    assert_eq!(page.tracks[1].track_index, U64(1));
    assert_eq!(page.tracks[2].id, U64(locked.0));
    assert!(page.tracks[2].locked);
    assert_eq!(exchange(&mut fixture, &send, &replies, remove), removed);
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), changed_history);
    let rollback = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            4,
            &document,
            vec![
                Edit::AddTrack {},
                Edit::RemoveTrack {
                    track: U64(nonempty.0),
                },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!(
        (rollback.code, rollback.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), changed_history);
    assert_eq!(ui(&fixture), original_ui);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                5,
                &document,
                vec![Edit::RemoveTrack {
                    track: U64(root_empty.0)
                }]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::NotFound
    );
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                6,
                &document,
                vec![Edit::RemoveTrack {
                    track: U64(locked.0)
                }]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                7,
                &initial.document,
                vec![Edit::RemoveTrack {
                    track: U64(locked.0)
                }]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), changed_history);
    let mut undo = request(8);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one Undo restores root row")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), original_history.1);
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, redo)
        .result
        .unwrap()
    else {
        panic!("one Redo removes root row")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(ui(&fixture), original_ui);
    let saved = fixture.path("removed-empty-root-track.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut focus = request(10);
    focus.document = Some(document);
    focus.command = Command::FocusGroup { clip: U64(group.0) };
    let Outcome::GroupFocused { document, clip } = exchange(&mut fixture, &send, &replies, focus)
        .result
        .unwrap()
    else {
        panic!("ordinary child GroupTabs navigation")
    };
    assert_eq!(clip, U64(group.0));
    assert_eq!(fixture.app.doc.editor.path(), &[group]);
    let mut select = request(11);
    select.document = Some(document.clone());
    select.command = Command::SelectClips {
        clips: vec![U64(child_clip.0)],
    };
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, select).result,
        Ok(Outcome::SelectionChanged { .. })
    ));
    fixture.app.state.focused_track = 0;
    fixture.app.state.playhead = Time::from_millis(444) + Time(9);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(900)));
    let child_ui = ui(&fixture);
    let before_child = fixture.app.root_project().clone();
    let remove_child = edit(
        12,
        &document,
        vec![Edit::RemoveTrack {
            track: U64(child_empty.0),
        }],
    );
    let removed_child = exchange(&mut fixture, &send, &replies, remove_child.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = removed_child.result.as_ref().unwrap()
    else {
        panic!("one current child row removed")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![EditResult::RemoveTrack {
            track: U64(child_empty.0)
        }]
    );
    let mut child_expected = before_child.clone();
    let tl = child_expected.timeline.at_path_mut(&[group]).unwrap();
    let at = tl.track_index(child_empty).unwrap();
    tl.tracks.remove(at);
    assert_eq!(
        fixture.app.root_project(),
        &child_expected,
        "only focused child vector changes; wrappers and root siblings stay exact"
    );
    assert_eq!(ui(&fixture), child_ui);
    let Outcome::TracksInfo {
        inspection: child_page,
    } = exchange(&mut fixture, &send, &replies, tracks(13, &document))
        .result
        .unwrap()
    else {
        panic!("current child saved IDs")
    };
    assert_eq!(child_page.track_count, U64(1));
    assert_eq!(child_page.tracks[0].track_index, U64(0));
    assert_ne!(child_page.tracks[0].id, U64(child_empty.0));
    let child_history = history(&fixture);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, remove_child),
        removed_child
    );
    assert_eq!(history(&fixture), child_history);
    let mut undo = request(14);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one Undo restores child row")
    };
    assert_eq!(fixture.app.root_project(), &before_child);
    assert_eq!(fixture.app.doc.editor.path(), &[group]);
    let mut redo = request(15);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, redo)
        .result
        .unwrap()
    else {
        panic!("one Redo removes child row")
    };
    assert_eq!(fixture.app.root_project(), &child_expected);
    assert_eq!(ui(&fixture), child_ui);
    let saved = fixture.path("removed-empty-child-track.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &child_expected
    );
    let mut root = request(16);
    root.document = Some(document);
    root.command = Command::FocusRoot {};
    let Outcome::FocusChanged { document, .. } = exchange(&mut fixture, &send, &replies, root)
        .result
        .unwrap()
    else {
        panic!("ordinary Root return")
    };
    assert!(fixture.app.doc.editor.path().is_empty());
    assert_eq!(ui(&fixture), original_ui);
    let Outcome::TracksInfo {
        inspection: root_page,
    } = exchange(&mut fixture, &send, &replies, tracks(17, &document))
        .result
        .unwrap()
    else {
        panic!("root IDs remain root-local")
    };
    assert_eq!(root_page.track_count, U64(3));
    assert_eq!(fixture.app.root_project(), &child_expected);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
