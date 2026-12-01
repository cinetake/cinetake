//! The ordinary append edit through the single MCP tool and authenticated pipe.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{Clip, ClipSource, Group, Timeline, Track};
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
fn inspect(sequence: u64) -> Request {
    let mut req = request(sequence);
    req.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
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
    selection: Vec<ct_model::ClipId>,
    focused_track: usize,
    caption: Option<ct_model::captions::CaptionId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}
fn ui(fixture: &Fixture) -> UiSnapshot {
    UiSnapshot {
        selection: fixture.app.state.selection.clone(),
        focused_track: fixture.app.state.focused_track,
        caption: fixture.app.state.timeline.captions.selected,
        playhead: fixture.app.state.playhead,
        range: fixture.app.state.timeline.range,
    }
}

#[test]
fn actual_mcp_add_track_strict_atomic_retry_inspect_undo_reopen_and_focused_scope() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    let mut group = None;
    let mut child_clip = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        let mut child = Timeline::with_tracks(1);
        child_clip = Some(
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
        let id = project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900),
            "Retained root cue".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
        project.timeline.tracks[0].name = Some("Existing lane".into());
        project.timeline.tracks[0].muted = true;
    });
    let group = group.unwrap();
    let child_clip = child_clip.unwrap();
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
            .contains(&json!("add_track"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "add_track")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["edit"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(
        rule["then"]["properties"],
        json!({"edit":{"const":"add_track"}})
    );
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("bootstrap reference expected")
    };
    for bad in [
        json!({"edit":"add_track","track":"1"}),
        json!({"edit":"add_track","index":0}),
        json!({"edit":"add_track","name":null}),
    ] {
        let mut malformed = call(101, &edit(2, &initial.document, vec![Edit::AddTrack {}]));
        malformed["params"]["arguments"]["command"]["operations"][0] = bad;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut fixture, &replies)["error"]["code"], -32602);
        assert_eq!(
            exchanges.load(Ordering::SeqCst),
            1,
            "malformed arguments never reach the pipe or consume sequence2"
        );
        assert_eq!(fixture.app.root_project(), &original);
        assert_eq!(history(&fixture), original_history);
        assert_eq!(ui(&fixture), original_ui);
    }
    let change = edit(
        2,
        &initial.document,
        vec![Edit::AddTrack {}, Edit::AddTrack {}],
    );
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one atomic append batch expected")
    };
    let document = document.clone();
    let mut expected = original.clone();
    let a = expected.timeline.add_track(expected.timeline.tracks.len());
    let b = expected.timeline.add_track(expected.timeline.tracks.len());
    assert_ne!(a, b);
    assert_eq!(
        operations,
        &vec![
            EditResult::AddTrack { track: U64(a.0) },
            EditResult::AddTrack { track: U64(b.0) }
        ]
    );
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "only default appended rows and ordinary allocation metadata change"
    );
    assert_eq!(expected.timeline.tracks.last(), Some(&Track::new(b)));
    assert_eq!(
        ui(&fixture),
        original_ui,
        "appending never selects the new rows or changes idle view times"
    );
    let applied_history = history(&fixture);
    assert_ne!(applied_history.1, original_history.1);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), changed);
    assert_eq!(history(&fixture), applied_history);
    assert_eq!(fixture.app.root_project(), &expected);
    let Outcome::TracksInfo { inspection: page } =
        exchange(&mut fixture, &send, &replies, tracks(3, &document))
            .result
            .unwrap()
    else {
        panic!("track readback expected")
    };
    assert_eq!(page.track_count, U64(4));
    assert_eq!(page.tracks[2].id, U64(a.0));
    assert_eq!(page.tracks[2].track_index, U64(2));
    assert_eq!(page.tracks[2].name, None);
    assert!(!page.tracks[2].locked && !page.tracks[2].hidden && !page.tracks[2].muted);
    assert_eq!(page.tracks[2].clip_count, U64(0));
    assert_eq!(page.tracks[3].id, U64(b.0));
    let rollback = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            4,
            &document,
            vec![
                Edit::AddTrack {},
                Edit::SetTrackMuted {
                    track: U64(u64::MAX),
                    muted: true,
                },
            ],
        ),
    );
    let failure = rollback.result.unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), applied_history);
    assert_eq!(ui(&fixture), original_ui);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(5, &initial.document, vec![Edit::AddTrack {}])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    fixture
        .app
        .reopen_live_edit(applied_history.1, "Human track typing stays owned");
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(6, &document, vec![Edit::AddTrack {}])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit();
    assert_eq!(history(&fixture), applied_history);
    let mut undo = request(7);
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
        panic!("one Undo removes both added tracks")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), original_history.1);
    let mut redo = request(8);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(ui(&fixture), original_ui);
    let path = fixture.path("added-tracks.ctproj");
    fixture.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );

    // Ordinary focus chooses the existing child timeline; AddTrack itself never
    // navigates, selects a destination, or appends a sibling in the root.
    let nested_playhead = fixture.app.state.playhead;
    let nested_range = fixture.app.state.timeline.range;
    crate::ui::groups::open(&mut fixture.app, group);
    assert_eq!(fixture.app.doc.editor.path(), &[group]);
    // Set the explicit child-local view after normal GroupTabs admission, so
    // history restores this actual tab instead of first synchronizing raw focus.
    fixture.app.state.playhead = nested_playhead;
    fixture.app.state.timeline.range = nested_range;
    fixture.app.set_selection(vec![child_clip]);
    let nested_ui = ui(&fixture);
    let nested_before = fixture.app.root_project().clone();
    let Outcome::Inspection(child) = exchange(&mut fixture, &send, &replies, inspect(9))
        .result
        .unwrap()
    else {
        panic!("focused child reference expected")
    };
    assert_eq!(child.document.focus, vec![U64(group.0)]);
    let add_child = edit(10, &child.document, vec![Edit::AddTrack {}]);
    let added = exchange(&mut fixture, &send, &replies, add_child.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = added.result.as_ref().unwrap()
    else {
        panic!("focused ordinary append expected")
    };
    let child_document = document.clone();
    let mut nested_expected = nested_before.clone();
    let tl = nested_expected.timeline.at_path_mut(&[group]).unwrap();
    let child_track = tl.add_track(tl.tracks.len());
    assert_eq!(
        operations,
        &vec![EditResult::AddTrack {
            track: U64(child_track.0)
        }]
    );
    assert_eq!(fixture.app.root_project(), &nested_expected);
    assert_eq!(ui(&fixture), nested_ui);
    assert_eq!(exchange(&mut fixture, &send, &replies, add_child), added);
    let Outcome::TracksInfo {
        inspection: child_page,
    } = exchange(&mut fixture, &send, &replies, tracks(11, &child_document))
        .result
        .unwrap()
    else {
        panic!("focused track page expected")
    };
    assert_eq!(child_page.track_count, U64(2));
    assert_eq!(child_page.tracks[1].id, U64(child_track.0));
    assert_eq!(child_page.tracks[1].track_index, U64(1));
    let mut undo = request(12);
    undo.document = Some(child_document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one child Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &nested_before);
    assert_eq!(fixture.app.doc.editor.path(), &[group]);
    let mut redo = request(13);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &nested_expected);
    assert_eq!(ui(&fixture), nested_ui);
    let nested_path = fixture.path("added-child-track.ctproj");
    fixture.app.doc.save_as(&nested_path).unwrap();
    assert_eq!(
        crate::document::Document::open(&nested_path)
            .unwrap()
            .root_project(),
        &nested_expected
    );
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(14, &initial.document, vec![Edit::AddTrack {}])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    fixture.app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        project.timeline.tracks[at.track].locked = true;
    });
    let locked_project = fixture.app.root_project().clone();
    let locked_history = history(&fixture);
    let locked_ui = ui(&fixture);
    let Outcome::Inspection(locked) = exchange(&mut fixture, &send, &replies, inspect(15))
        .result
        .unwrap()
    else {
        panic!("locked read-only reference expected")
    };
    assert!(locked.scope_locked);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(16, &locked.document, vec![Edit::AddTrack {}])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(fixture.app.root_project(), &locked_project);
    assert_eq!(history(&fixture), locked_history);
    assert_eq!(ui(&fixture), locked_ui);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
