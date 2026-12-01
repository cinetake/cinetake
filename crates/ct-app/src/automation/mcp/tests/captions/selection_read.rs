//! One actual authenticated raw-selection observation case; no selection action.
use super::*;
use crate::automation::protocol::{Inspection, SelectionCaption, SelectionInfo};
use ct_model::{ClipId, captions::CaptionId};

fn exchange(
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
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.timeline.captions.selected,
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
        fixture.app.doc.editor.path().to_vec(),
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
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.timeline.captions.selected,
            fixture.app.state.playhead,
            fixture.app.state.timeline.range,
            fixture.app.doc.editor.path().to_vec()
        ),
        ui
    );
    reply
}
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!("actual current inspection expected")
    };
    page
}

#[test]
fn actual_mcp_selection_metadata_and_existing_ids_are_raw_bounded_and_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.state.selection.clear();
    fixture.app.state.timeline.captions.selected = None;
    let original = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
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
    let empty = exchange(&mut fixture, &send, &replies, &inspect);
    assert_eq!(
        page(&empty).selection,
        Some(SelectionInfo {
            clip_count: U64(0),
            caption: SelectionCaption::None
        })
    );
    assert!(page(&empty).selected_clips.is_empty());
    assert!(!page(&empty).selection_truncated);
    let mut legacy = serde_json::to_value(page(&empty)).unwrap();
    legacy.as_object_mut().unwrap().remove("selection");
    let parsed: Inspection = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        parsed.selection, None,
        "older omission is unknown, never zero clips or no caption"
    );
    assert_eq!(serde_json::to_value(parsed).unwrap(), legacy);
    for malformed in [
        json!({}),
        json!({"clip_count":"0"}),
        json!({"caption":null}),
        json!({"clip_count":0,"caption":null}),
        json!({"clip_count":"00","caption":null}),
        json!({"clip_count":"0","caption":0}),
        json!({"clip_count":"0","caption":"01"}),
        json!({"clip_count":"0","caption":null,"clips":[]}),
    ] {
        let mut bad = legacy.clone();
        bad["selection"] = malformed;
        assert!(serde_json::from_value::<Inspection>(bad).is_err());
    }
    // Intentionally raw UI fixture observations: no normal selection resolution,
    // model edit, partner expansion or edit authority is implied.
    let raw = vec![ClipId(999), fixture.clip, ClipId(999)];
    fixture.app.state.selection = raw.clone();
    fixture.app.state.timeline.captions.selected = Some(CaptionId(u64::MAX));
    let mut nonempty = inspect.clone();
    nonempty.sequence = U64(2);
    nonempty.document = Some(page(&empty).document.clone());
    let selected = exchange(&mut fixture, &send, &replies, &nonempty);
    assert_eq!(
        page(&selected).document,
        page(&empty).document,
        "UI-only selection changes need not change model references"
    );
    assert_eq!(
        page(&selected).selected_clips,
        raw.iter().map(|id| U64(id.0)).collect::<Vec<_>>()
    );
    assert!(!page(&selected).selection_truncated);
    assert_eq!(
        page(&selected).selection,
        Some(SelectionInfo {
            clip_count: U64(3),
            caption: SelectionCaption::Id(U64(u64::MAX))
        })
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &inspect),
        empty,
        "old sequence retains its original empty snapshot"
    );
    let many: Vec<_> = (0..70u64)
        .map(|index| {
            if index % 3 == 0 {
                fixture.clip
            } else {
                ClipId(u64::MAX - index)
            }
        })
        .collect();
    fixture.app.state.selection = many.clone();
    fixture.app.state.timeline.captions.selected = Some(CaptionId(0));
    fixture
        .app
        .reopen_live_edit(None, "Selection read cannot finish human typing");
    let mut current = nonempty.clone();
    current.sequence = U64(3);
    let many_read = exchange(&mut fixture, &send, &replies, &current);
    assert_eq!(
        page(&many_read).selected_clips,
        many.iter().take(64).map(|id| U64(id.0)).collect::<Vec<_>>()
    );
    assert_eq!(page(&many_read).selected_clips.len(), 64);
    assert!(page(&many_read).selection_truncated);
    assert_eq!(
        page(&many_read).selection,
        Some(SelectionInfo {
            clip_count: U64(70),
            caption: SelectionCaption::Id(U64(0))
        })
    );
    assert_eq!(
        serde_json::to_value(&page(&many_read).selection).unwrap(),
        json!({"clip_count":"70","caption":"0"})
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, &nonempty),
        selected,
        "retry does not silently refresh to current UI data"
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty()
        ),
        history
    );
    assert!(fixture.app.has_open_live_edit());
    fixture.app.finish_live_edit(); // Explicit generated fixture teardown only.
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
