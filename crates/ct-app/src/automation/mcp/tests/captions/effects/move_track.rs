//! Relative saved-track movement over the actual authenticated MCP/app service.
use super::*;
use crate::automation::protocol::{Edit, EditResult, TrackSide};
use ct_model::{Clip, ClipId, ClipSource, Project, TrackId};

fn movement(track: TrackId, anchor: TrackId, side: TrackSide) -> Edit {
    Edit::MoveTrack {
        track: U64(track.0),
        anchor: U64(anchor.0),
        side,
    }
}
fn history(fixture: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    )
}
fn view(fixture: &Fixture) -> (Vec<ClipId>, Time, Option<(Time, Time)>) {
    (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    )
}
fn center(project: &Project, expected: [u8; 4]) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 36], None).unwrap();
    let offset = (18 * 64 + 32) * 4;
    assert!(
        frame[offset..offset + 4]
            .iter()
            .zip(expected)
            .all(|(actual, expected)| actual.abs_diff(expected) <= 1),
        "opaque interior follows saved track layering"
    );
}

#[test]
fn actual_mcp_move_track_relative_order_layering_retry_noop_atomic_locks_and_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 36];
        let at = project.timeline.find(first).unwrap();
        project.timeline.tracks[at.track].clips[at.index].source =
            ClipSource::Color([240, 20, 40, 255]);
        project.timeline.tracks[0].name = Some("Saved red track".into());
        project.timeline.add_track(1);
        project.timeline.tracks[1].name = Some("Preserved crossing track".into());
        project.timeline.add_track(2);
        project.timeline.tracks[2].name = Some("Saved blue track".into());
        project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([20, 40, 240, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project.timeline.captions.add(
            Time::from_millis(1200),
            Time::from_millis(1700),
            "Unchanged manual caption".into(),
        );
    });
    fixture.app.set_selection(vec![first]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    fixture.app.state.clipboard = Some(fixture.app.root_project().timeline.copy_clips(&[first]));
    let original = fixture.app.root_project().clone();
    let red = original.timeline.tracks[0].id;
    let middle = original.timeline.tracks[1].id;
    let blue = original.timeline.tracks[2].id;
    let original_history = history(&fixture);
    let original_view = view(&fixture);
    let clipboard = fixture.app.state.clipboard.clone();
    center(&original, [20, 40, 240, 255]);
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
    let tools = answer(&mut fixture, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "move_track")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["edit", "track", "anchor", "side"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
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
    let change = command(
        2,
        initial.document.clone(),
        Command::EditBatch {
            operations: vec![movement(red, blue, TrackSide::Above)],
        },
    );
    let reply = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("relative Above movement expected")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![EditResult::MoveTrack { track: U64(red.0) }]
    );
    let mut above = original.clone();
    above.timeline.move_track(0, 2).unwrap();
    assert_eq!(fixture.app.root_project(), &above);
    assert_eq!(view(&fixture), original_view);
    assert_eq!(fixture.app.state.clipboard, clipboard);
    center(fixture.app.root_project(), [240, 20, 40, 255]);
    let above_history = history(&fixture);
    assert_ne!(above_history.1, original_history.1);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), reply);
    assert_eq!(history(&fixture), above_history);
    assert_eq!(fixture.app.root_project(), &above);
    let Outcome::TracksInfo { inspection: page } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            3,
            document.clone(),
            Command::InspectTracks {
                offset: U64(0),
                limit: 64,
            },
        ),
    )
    .result
    .unwrap() else {
        panic!("saved order readback expected")
    };
    assert_eq!(
        page.tracks.iter().map(|track| track.id).collect::<Vec<_>>(),
        vec![U64(middle.0), U64(blue.0), U64(red.0)]
    );
    assert_eq!(
        page.tracks
            .iter()
            .map(|track| track.track_index)
            .collect::<Vec<_>>(),
        vec![U64(0), U64(1), U64(2)]
    );
    assert_eq!(page.track_count, U64(3));
    let Outcome::Edited {
        document,
        changed: false,
        operations,
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            4,
            page.document,
            Command::EditBatch {
                operations: vec![movement(red, blue, TrackSide::Above)],
            },
        ),
    )
    .result
    .unwrap()
    else {
        panic!("already adjacent Above is an admitted noop")
    };
    assert_eq!(
        operations,
        vec![EditResult::MoveTrack { track: U64(red.0) }]
    );
    assert_eq!(history(&fixture), above_history);
    assert_eq!(fixture.app.root_project(), &above);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            command(
                5,
                initial.document,
                Command::EditBatch {
                    operations: vec![movement(red, blue, TrackSide::Below)]
                }
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            6,
            document,
            Command::EditBatch {
                operations: vec![movement(red, blue, TrackSide::Below)],
            },
        ),
    )
    .result
    .unwrap()
    else {
        panic!("relative Below movement expected")
    };
    let mut below = above.clone();
    below.timeline.move_track(2, 1).unwrap();
    assert_eq!(fixture.app.root_project(), &below);
    assert_eq!(view(&fixture), original_view);
    assert_eq!(fixture.app.state.clipboard, clipboard);
    center(fixture.app.root_project(), [20, 40, 240, 255]);
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(7, document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one Undo reverses the second move")
    };
    assert_eq!(fixture.app.root_project(), &above);
    assert_eq!(fixture.app.doc.editor.undo_id(), above_history.1);
    let Outcome::History { changed: true, .. } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(8, document, Command::Redo {}),
    )
    .result
    .unwrap() else {
        panic!("one Redo restores the second move")
    };
    assert_eq!(fixture.app.root_project(), &below);
    assert_eq!(view(&fixture), original_view);
    assert_eq!(fixture.app.state.clipboard, clipboard);
    let saved = fixture.path("relative-moved-tracks.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &below
    );

    // Fixture-owned lock change advances authority; acquire a fresh reference.
    fixture.app.doc.editor.apply_untracked(|project| {
        let index = project.timeline.track_index(blue).unwrap();
        project.timeline.tracks[index].locked = true;
    });
    let locked = fixture.app.root_project().clone();
    let locked_history = history(&fixture);
    let mut inspect = request(9);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(current) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("fresh lock-state reference expected")
    };
    let failure = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            10,
            current.document,
            Command::EditBatch {
                operations: vec![
                    movement(red, middle, TrackSide::Below),
                    movement(middle, blue, TrackSide::Above),
                ],
            },
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(
        fixture.app.root_project(),
        &locked,
        "later crossed-lock failure rolls back the first valid movement"
    );
    assert_eq!(history(&fixture), locked_history);
    assert_eq!(view(&fixture), original_view);
    assert_eq!(fixture.app.state.clipboard, clipboard);
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
