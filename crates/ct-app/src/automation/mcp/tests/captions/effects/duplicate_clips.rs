//! Duplicate the existing color clip through the same authenticated editing service.
use super::*;
use crate::automation::protocol::Edit;

#[test]
fn actual_mcp_duplicate_returns_new_ids_preserves_clipboard_retry_rollback_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let first = fixture.clip;
    let original = fixture.app.root_project().clone();
    fixture.app.state.clipboard = Some(original.timeline.copy_clips(&[first]));
    let clipboard = fixture.app.state.clipboard.clone();
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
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
                |r| client.exchange(r),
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
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("inspection expected")
    };
    let change = command(
        2,
        initial.document,
        Command::EditBatch {
            operations: vec![Edit::DuplicateClips {
                clips: vec![U64(first.0)],
            }],
        },
    );
    let reply = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("duplicate expected")
    };
    let document = document.clone();
    let [protocol::EditResult::DuplicateClips { created }] = operations.as_slice() else {
        panic!("created IDs expected")
    };
    assert_eq!(created.len(), 1);
    assert_ne!(created[0], U64(first.0));
    let copied = fixture
        .app
        .root_project()
        .timeline
        .clip(ct_model::ClipId(created[0].0))
        .unwrap();
    assert_eq!(copied.start, Time::from_millis(2000));
    assert_eq!(copied.duration, Time::from_millis(2000));
    assert_eq!(copied.source, original.timeline.clip(first).unwrap().source);
    assert_eq!(
        fixture.app.root_project().timeline.clip(first),
        original.timeline.clip(first)
    );
    let expected = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    assert_eq!(exchange(&mut fixture, &send, &replies, change), reply);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let failed = exchange(
        &mut fixture,
        &send,
        &replies,
        command(
            3,
            document.clone(),
            Command::EditBatch {
                operations: vec![
                    Edit::DuplicateClips {
                        clips: vec![U64(first.0)],
                    },
                    Edit::RenameClip {
                        clip: U64(u64::MAX),
                        name: Some("refuse".into()),
                    },
                ],
            },
        ),
    );
    assert!(failed.result.is_err());
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let saved = fixture.path("duplicate.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(4, document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let Outcome::History { changed: true, .. } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(5, document, Command::Redo {}),
    )
    .result
    .unwrap() else {
        panic!("redo expected")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(fixture.app.state.clipboard, clipboard);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    let frame = ct_engine::export::render_frame(
        fixture.app.root_project(),
        Time::from_millis(2500),
        [64, 36],
        None,
    )
    .unwrap();
    let offset = (18 * 64 + 32) * 4;
    assert!(
        frame[offset..offset + 4]
            .iter()
            .zip([20u8, 40, 60, 255])
            .all(|(a, b)| a.abs_diff(b) <= 1)
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
