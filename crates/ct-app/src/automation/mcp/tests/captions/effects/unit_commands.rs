//! Malformed MCP typed arguments refuse before the authenticated pipe exchange.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Debug, PartialEq)]
struct Protected {
    project: ct_model::Project,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    path: Option<std::path::PathBuf>,
    selection: Vec<ct_model::ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}
fn protected(fixture: &Fixture) -> Protected {
    Protected {
        project: fixture.app.root_project().clone(),
        revision: fixture.app.doc.editor.revision(),
        undo: fixture.app.doc.editor.undo_id(),
        redo: fixture.app.doc.editor.redo_id(),
        dirty: fixture.app.doc.is_dirty(),
        path: fixture.app.doc.path.clone(),
        selection: fixture.app.state.selection.clone(),
        playhead: fixture.app.state.playhead,
        range: fixture.app.state.timeline.range,
    }
}

#[test]
fn actual_authenticated_mcp_malformed_undo_redo_refuse_before_exchange_then_valid_history_works() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let original = fixture.app.root_project().clone();
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    let exchanged = Arc::new(AtomicUsize::new(0));
    let observed = exchanged.clone();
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
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(info) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("fresh current reference expected")
    };
    let rename = command(
        2,
        info.document,
        Command::EditBatch {
            operations: vec![protocol::Edit::RenameClip {
                clip: U64(fixture.clip.0),
                name: Some("Owned history fixture".into()),
            }],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, rename)
        .result
        .unwrap()
    else {
        panic!("one actual history entry expected")
    };
    let renamed = fixture.app.root_project().clone();
    assert_ne!(renamed, original);
    assert!(fixture.app.doc.editor.can_undo());
    assert!(!fixture.app.doc.editor.can_redo());
    let undo = command(3, document, Command::Undo {});
    for field in ["clip", "path"] {
        let before = protected(&fixture);
        let calls = exchanged.load(Ordering::SeqCst);
        let mut malformed = call(20, &undo);
        malformed["params"]["arguments"]["command"][field] = json!("not-authorized");
        send.send(lines(&[malformed])).unwrap();
        let response = answer(&mut fixture, &replies);
        assert_eq!(response["error"]["code"], -32602);
        assert!(response.get("result").is_none());
        assert_eq!(
            exchanged.load(Ordering::SeqCst),
            calls,
            "MCP parse refusal never forwards raw bytes to the authenticated service"
        );
        assert_eq!(
            protected(&fixture),
            before,
            "current-ref malformed Undo cannot mutate available history"
        );
    }
    let Outcome::History {
        document,
        changed: true,
        can_undo: false,
        can_redo: true,
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("same sequence valid Undo proves malformed calls did not consume service ledger")
    };
    assert_eq!(fixture.app.root_project(), &original);
    let redo = command(4, document, Command::Redo {});
    for field in ["clip", "path"] {
        let before = protected(&fixture);
        let calls = exchanged.load(Ordering::SeqCst);
        let mut malformed = call(21, &redo);
        malformed["params"]["arguments"]["command"][field] = json!("not-authorized");
        send.send(lines(&[malformed])).unwrap();
        let response = answer(&mut fixture, &replies);
        assert_eq!(response["error"]["code"], -32602);
        assert!(response.get("result").is_none());
        assert_eq!(exchanged.load(Ordering::SeqCst), calls);
        assert_eq!(
            protected(&fixture),
            before,
            "malformed Redo keeps complete Project/history/UI state"
        );
    }
    let Outcome::History {
        changed: true,
        can_undo: true,
        can_redo: false,
        ..
    } = exchange(&mut fixture, &send, &replies, redo)
        .result
        .unwrap()
    else {
        panic!("same sequence valid Redo still uses normal action")
    };
    assert_eq!(fixture.app.root_project(), &renamed);
    assert_eq!(
        exchanged.load(Ordering::SeqCst),
        4,
        "only Inspect/Rename/validUndo/validRedo reached the service"
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
