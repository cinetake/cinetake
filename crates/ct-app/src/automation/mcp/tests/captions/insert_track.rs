//! Both saved-anchor sides through one real MCP/pipe root and Group workflow.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, TrackSide};
use ct_model::{Clip, ClipSource, Group, Timeline, Track, TrackId};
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
fn insert(anchor: TrackId, side: TrackSide) -> Edit {
    Edit::InsertTrack {
        anchor: U64(anchor.0),
        side,
    }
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
fn view(fixture: &Fixture) -> (Vec<ct_model::ClipId>, Time, Option<(Time, Time)>) {
    (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    )
}

#[test]
fn actual_mcp_insert_tracks_around_locked_saved_anchors_strict_retry_atomic_history_and_group_scope()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    let anchor = fixture.app.root_project().timeline.tracks[0].id;
    let mut group = None;
    let mut child_anchor = None;
    let mut child_clip = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].locked = true;
        project.timeline.tracks[0].name = Some("Unchanged locked anchor".into());
        let group_track = project.timeline.tracks.len();
        project.timeline.add_track(group_track);
        let mut child = Timeline::with_tracks(2);
        child_anchor = Some(child.tracks[0].id);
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
        child.tracks[0].locked = true;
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
        let cue = project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900),
            "Retained root manual cue".into(),
        );
        let cue = project.timeline.captions.cue_mut(cue).unwrap();
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
    });
    let group = group.unwrap();
    let child_anchor = child_anchor.unwrap();
    let child_clip = child_clip.unwrap();
    fixture.app.set_selection(vec![first]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let original = fixture.app.root_project().clone();
    let original_history = history(&fixture);
    let original_view = view(&fixture);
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
            .contains(&json!("insert_track"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "insert_track")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["edit", "anchor", "side"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(rule["then"]["properties"]["anchor"]["type"], "string");
    assert_eq!(
        rule["then"]["properties"]["side"],
        json!({"type":"string","enum":["above","below"]})
    );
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
        json!({"edit":"insert_track","side":"above"}),
        json!({"edit":"insert_track","anchor":anchor.0.to_string()}),
        json!({"edit":"insert_track","anchor":anchor.0.to_string(),"side":null}),
        json!({"edit":"insert_track","anchor":anchor.0.to_string(),"side":"Above"}),
        json!({"edit":"insert_track","anchor":anchor.0.to_string(),"side":"left"}),
        json!({"edit":"insert_track","anchor":1,"side":"below"}),
        json!({"edit":"insert_track","anchor":"01","side":"below"}),
        json!({"edit":"insert_track","anchor":anchor.0.to_string(),"side":"below","index":0}),
    ] {
        let mut malformed = call(
            101,
            &edit(2, &initial.document, vec![insert(anchor, TrackSide::Below)]),
        );
        malformed["params"]["arguments"]["command"]["operations"][0] = operation;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut fixture, &replies)["error"]["code"], -32602);
        assert_eq!(
            exchanges.load(Ordering::SeqCst),
            1,
            "malformed args never exchange or consume sequence2"
        );
        assert_eq!(fixture.app.root_project(), &original);
        assert_eq!(history(&fixture), original_history);
        assert_eq!(view(&fixture), original_view);
    }
    let change = edit(
        2,
        &initial.document,
        vec![
            insert(anchor, TrackSide::Below),
            insert(anchor, TrackSide::Above),
        ],
    );
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one atomic relative-insert batch")
    };
    let document = document.clone();
    let mut expected = original.clone();
    let index = expected.timeline.track_index(anchor).unwrap();
    let below = expected.timeline.add_track(index);
    let index = expected.timeline.track_index(anchor).unwrap();
    let above = expected.timeline.add_track(index + 1);
    assert_ne!(below, above);
    assert_eq!(
        operations,
        &vec![
            EditResult::InsertTrack {
                track: U64(below.0)
            },
            EditResult::InsertTrack {
                track: U64(above.0)
            }
        ]
    );
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "ordinary default rows only; locked anchor and every old field remain exact"
    );
    assert_eq!(expected.timeline.tracks[0], Track::new(below));
    assert_eq!(expected.timeline.tracks[2], Track::new(above));
    assert_eq!(expected.timeline.tracks[1], original.timeline.tracks[0]);
    assert!(expected.timeline.tracks[1].locked);
    assert_eq!(view(&fixture), original_view);
    let changed_history = history(&fixture);
    assert_ne!(changed_history.1, original_history.1);
    let Outcome::TracksInfo { inspection: page } =
        exchange(&mut fixture, &send, &replies, tracks(3, &document))
            .result
            .unwrap()
    else {
        panic!("relative order readback")
    };
    assert_eq!(page.track_count, U64(4));
    assert_eq!(
        page.tracks.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![
            U64(below.0),
            U64(anchor.0),
            U64(above.0),
            U64(original.timeline.tracks[1].id.0)
        ]
    );
    assert_eq!(
        page.tracks
            .iter()
            .map(|row| row.track_index)
            .collect::<Vec<_>>(),
        vec![U64(0), U64(1), U64(2), U64(3)]
    );
    assert!(page.tracks[1].locked);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), changed);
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
                insert(anchor, TrackSide::Above),
                insert(TrackId(u64::MAX), TrackSide::Below),
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!(
        (rollback.code, rollback.operation),
        (Code::NotFound, Some(1))
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), changed_history);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(5, &initial.document, vec![insert(anchor, TrackSide::Below)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let mut undo = request(6);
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
        panic!("one Undo removes both rows")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), original_history.1);
    let mut redo = request(7);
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
        panic!("one Redo restores both rows")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(view(&fixture), original_view);
    let saved = fixture.path("relative-root-tracks.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut focus = request(8);
    focus.document = Some(document);
    focus.command = Command::FocusGroup { clip: U64(group.0) };
    let Outcome::GroupFocused { document, .. } = exchange(&mut fixture, &send, &replies, focus)
        .result
        .unwrap()
    else {
        panic!("ordinary GroupTabs entry")
    };
    let mut select = request(9);
    select.document = Some(document.clone());
    select.command = Command::SelectClips {
        clips: vec![U64(child_clip.0)],
    };
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, select).result,
        Ok(Outcome::SelectionChanged { .. })
    ));
    fixture.app.state.playhead = Time::from_millis(444) + Time(9);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(900)));
    let child_view = view(&fixture);
    let before_child = fixture.app.root_project().clone();
    let change_child = edit(
        10,
        &document,
        vec![
            insert(child_anchor, TrackSide::Above),
            insert(child_anchor, TrackSide::Below),
        ],
    );
    let changed_child = exchange(&mut fixture, &send, &replies, change_child.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed_child.result.as_ref().unwrap()
    else {
        panic!("both sides of current locked child anchor")
    };
    let document = document.clone();
    let mut child_expected = before_child.clone();
    let tl = child_expected.timeline.at_path_mut(&[group]).unwrap();
    let index = tl.track_index(child_anchor).unwrap();
    let child_above = tl.add_track(index + 1);
    let index = tl.track_index(child_anchor).unwrap();
    let child_below = tl.add_track(index);
    assert_eq!(
        operations,
        &vec![
            EditResult::InsertTrack {
                track: U64(child_above.0)
            },
            EditResult::InsertTrack {
                track: U64(child_below.0)
            }
        ]
    );
    assert_eq!(
        fixture.app.root_project(),
        &child_expected,
        "only current child tracks/counter change; every wrapper stays exact"
    );
    assert_eq!(view(&fixture), child_view);
    let Outcome::TracksInfo { inspection: page } =
        exchange(&mut fixture, &send, &replies, tracks(11, &document))
            .result
            .unwrap()
    else {
        panic!("child saved-order page")
    };
    assert_eq!(page.track_count, U64(4));
    assert_eq!(
        page.tracks[..3]
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        vec![U64(child_below.0), U64(child_anchor.0), U64(child_above.0)]
    );
    assert!(page.tracks[1].locked);
    let child_history = history(&fixture);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, change_child),
        changed_child
    );
    assert_eq!(history(&fixture), child_history);
    let mut undo = request(12);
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
        panic!("one child Undo")
    };
    assert_eq!(fixture.app.root_project(), &before_child);
    assert_eq!(fixture.app.doc.editor.path(), &[group]);
    let mut redo = request(13);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    let Outcome::History { changed: true, .. } = exchange(&mut fixture, &send, &replies, redo)
        .result
        .unwrap()
    else {
        panic!("one child Redo")
    };
    assert_eq!(fixture.app.root_project(), &child_expected);
    assert_eq!(view(&fixture), child_view);
    let saved = fixture.path("relative-child-tracks.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &child_expected
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
