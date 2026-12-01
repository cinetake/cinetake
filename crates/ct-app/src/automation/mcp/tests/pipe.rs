//! Actual MCP protocol loop over the real authenticated app pipe, no CLI process.
use std::sync::mpsc;
use std::thread;

use super::*;
use crate::automation::{app_tests::Fixture, protocol::Inspection, transport::Client};

#[test]
fn actual_stdio_adapter_loop_reaches_pipe_inspection_without_project_mutation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let original = fixture.app.root_project().clone();
    let history = fixture.app.doc.editor.undo_id();
    let (pipe, token) = fixture.credentials();
    let mut input = ready();
    input.push(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
    let request = Request {
        version: protocol::API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    };
    input.push(call(2, &request));
    let input = lines(&input);
    let (output, done) = mpsc::channel();
    let worker = thread::spawn(move || {
        let result = (|| -> std::io::Result<Vec<u8>> {
            let mut client = Client::connect(&pipe, &token)?;
            let mut bytes = Vec::new();
            serve(Cursor::new(input), &mut bytes, |request| {
                client.exchange(request)
            })?;
            Ok(bytes)
        })();
        let _ = output.send(result);
    });
    fixture.own_worker(worker);
    let result = fixture.pump(|| done.try_recv().ok());
    fixture.join_worker();
    let bytes = result.unwrap();
    let replies = replies(&bytes);
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0]["result"]["protocolVersion"], MCP_VERSION);
    assert_eq!(replies[1]["result"]["tools"][0]["name"], TOOL_NAME);
    assert_eq!(replies[2]["result"]["isError"], false);
    let reply: Reply =
        serde_json::from_value(replies[2]["result"]["structuredContent"].clone()).unwrap();
    let inspection: Inspection = match reply.result.unwrap() {
        Outcome::Inspection(value) => value,
        other => panic!("expected actual service inspection, got {other:?}"),
    };
    assert_eq!(reply.sequence, U64(1));
    assert_eq!(inspection.clip_count, U64(1));
    assert_eq!(inspection.clips[0].id, U64(fixture.clip.0));
    assert_eq!(
        inspection.document.instance,
        U64(fixture.app.doc.instance_id())
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), history);
    fixture.close();
}
