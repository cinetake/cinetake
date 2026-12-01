//! Explicit selection over the real authenticated pipe and the single MCP tool.
use super::*;
use crate::automation::protocol::DocumentRef;
use ct_model::{Clip, ClipSource};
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
fn select(sequence: u64, document: &DocumentRef, clips: Vec<U64>) -> Request {
    let mut req = request(sequence);
    req.document = Some(document.clone());
    req.command = Command::SelectClips { clips };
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
fn changed(reply: &Reply, document: &DocumentRef, changed: bool) {
    assert_eq!(
        reply.result.as_ref().unwrap(),
        &Outcome::SelectionChanged {
            document: document.clone(),
            changed
        }
    );
}

#[test]
fn actual_mcp_select_clips_strict_args_order_clear_noop_and_retry_never_replays_ui_state() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    let mut second = None;
    let mut caption = None;
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
        let id = project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([80, 60, 40, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        second = Some(id);
        project.timeline.link_clips(&[first, id]).unwrap();
        project.timeline.tracks[1].locked = true;
        caption = Some(project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(800),
            "Retained manual cue".into(),
        ));
    });
    let second = second.unwrap();
    fixture.app.set_selection(vec![first]);
    crate::ui::captions::select(&mut fixture.app, caption);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let original = fixture.app.root_project().clone();
    let original_history = history(&fixture);
    let times = (fixture.app.state.playhead, fixture.app.state.timeline.range);
    let initial_owner = crate::ui::audio_stream::selection_owner(&fixture.app);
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
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"];
    assert!(
        schema["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("select_clips"))
    );
    assert_eq!(schema["properties"]["clips"]["maxItems"], 64);
    assert_eq!(schema["properties"]["clips"]["minItems"], 0);
    assert_eq!(schema["properties"]["clips"]["uniqueItems"], true);
    assert_eq!(schema["properties"]["clips"]["items"]["type"], "string");
    let condition = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "select_clips")
        .unwrap();
    assert_eq!(condition["then"]["required"], json!(["command", "clips"]));
    assert_eq!(condition["then"]["additionalProperties"], false);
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
        panic!("current document reference expected")
    };
    assert_eq!(initial.selected_clips, vec![U64(first.0)]);
    assert_eq!(exchanges.load(Ordering::SeqCst), 1);
    for command in [
        json!({"command":"select_clips"}),
        json!({"command":"select_clips","clips":null}),
        json!({"command":"select_clips","clips":[1]}),
        json!({"command":"select_clips","clips":["01"]}),
        json!({"command":"select_clips","clips":[],"track":"0"}),
    ] {
        let mut malformed = call(101, &select(2, &initial.document, vec![U64(second.0)]));
        malformed["params"]["arguments"]["command"] = command;
        send.send(lines(&[malformed])).unwrap();
        assert_eq!(answer(&mut fixture, &replies)["error"]["code"], -32602);
        assert_eq!(
            exchanges.load(Ordering::SeqCst),
            1,
            "malformed input never consumes sequence2"
        );
        assert_eq!(fixture.app.state.selection, vec![first]);
        assert_eq!(fixture.app.state.timeline.captions.selected, caption);
        assert!(Arc::ptr_eq(
            &initial_owner,
            &crate::ui::audio_stream::selection_owner(&fixture.app)
        ));
    }
    let change = select(2, &initial.document, vec![U64(second.0)]);
    let applied = exchange(&mut fixture, &send, &replies, change.clone());
    changed(&applied, &initial.document, true);
    assert_eq!(
        fixture.app.state.selection,
        vec![second],
        "local locks are inspectable; links never expand"
    );
    assert_eq!(fixture.app.state.timeline.captions.selected, None);
    assert!(!Arc::ptr_eq(
        &initial_owner,
        &crate::ui::audio_stream::selection_owner(&fixture.app)
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(history(&fixture), original_history);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        times
    );
    // A human selection change needs no new model revision. A receipt must not
    // replay the earlier choice over that newer UI state.
    fixture.app.set_selection(vec![first]);
    let human_owner = crate::ui::audio_stream::selection_owner(&fixture.app);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), applied);
    assert_eq!(fixture.app.state.selection, vec![first]);
    assert!(Arc::ptr_eq(
        &human_owner,
        &crate::ui::audio_stream::selection_owner(&fixture.app)
    ));
    changed(
        &exchange(
            &mut fixture,
            &send,
            &replies,
            select(3, &initial.document, vec![U64(second.0), U64(first.0)]),
        ),
        &initial.document,
        true,
    );
    assert_eq!(
        fixture.app.state.selection,
        vec![second, first],
        "supplied order is retained"
    );
    let chosen_owner = crate::ui::audio_stream::selection_owner(&fixture.app);
    changed(
        &exchange(
            &mut fixture,
            &send,
            &replies,
            select(4, &initial.document, vec![U64(second.0), U64(first.0)]),
        ),
        &initial.document,
        false,
    );
    assert!(Arc::ptr_eq(
        &chosen_owner,
        &crate::ui::audio_stream::selection_owner(&fixture.app)
    ));
    changed(
        &exchange(
            &mut fixture,
            &send,
            &replies,
            select(5, &initial.document, vec![]),
        ),
        &initial.document,
        true,
    );
    let empty_owner = crate::ui::audio_stream::selection_owner(&fixture.app);
    changed(
        &exchange(
            &mut fixture,
            &send,
            &replies,
            select(6, &initial.document, vec![]),
        ),
        &initial.document,
        false,
    );
    assert!(Arc::ptr_eq(
        &empty_owner,
        &crate::ui::audio_stream::selection_owner(&fixture.app)
    ));
    let mut readback = request(7);
    readback.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(current) = exchange(&mut fixture, &send, &replies, readback)
        .result
        .unwrap()
    else {
        panic!("selection must be observable through existing inspect")
    };
    assert!(current.selected_clips.is_empty());
    assert_eq!(
        current.document, initial.document,
        "UI selection does not fabricate model revisions"
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(history(&fixture), original_history);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        times,
        "idle no-preview fixture keeps view times"
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
