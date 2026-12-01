//! Opt-in acceptance of the real console entry point, without devices or capture.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command as ProcessCommand, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};

use super::*;
use crate::automation::{
    app_tests::Fixture,
    protocol::{Edit, EditResult, I64},
};

struct Console {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<Value>,
    reader: Option<JoinHandle<()>>,
    errors: Option<JoinHandle<Vec<u8>>>,
}

impl Console {
    fn start(pipe: Option<&str>, token: Option<&str>) -> Self {
        let executable = std::env::var_os("CT_MCP_TEST_CLI")
            .expect("set CT_MCP_TEST_CLI to the freshly built console binary");
        assert!(std::path::Path::new(&executable).is_absolute());
        let mut command = ProcessCommand::new(executable);
        command
            .arg("--mcp")
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW, owned console child only.
            .env_remove("CT_AUTOMATION_PIPE")
            .env_remove("CT_AUTOMATION_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(pipe) = pipe {
            command.env("CT_AUTOMATION_PIPE", pipe);
        }
        if let Some(token) = token {
            command.env("CT_AUTOMATION_TOKEN", token);
        }
        let mut child = command.spawn().unwrap();
        let input = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (send, output) = mpsc::channel();
        let reader = thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                let count = stdout
                    .by_ref()
                    .take(MAX_OUTPUT_BYTES as u64 + 2)
                    .read_until(b'\n', &mut line)
                    .unwrap();
                if count == 0 {
                    break;
                }
                assert!(count <= MAX_OUTPUT_BYTES + 1 && line.last() == Some(&b'\n'));
                let message = serde_json::from_slice(&line).expect("stdout is only JSON-RPC");
                if send.send(message).is_err() {
                    break;
                }
            }
        });
        let errors = thread::spawn(move || {
            let mut bytes = Vec::new();
            stderr.take(64 * 1024 + 1).read_to_end(&mut bytes).unwrap();
            bytes
        });
        Self {
            child,
            input,
            output,
            reader: Some(reader),
            errors: Some(errors),
        }
    }

    fn send(&mut self, message: Value) {
        let input = self.input.as_mut().unwrap();
        serde_json::to_writer(&mut *input, &message).unwrap();
        input.write_all(b"\n").unwrap();
        input.flush().unwrap();
    }

    fn receive(&self, fixture: &mut Fixture) -> Value {
        fixture.pump(|| self.output.try_recv().ok())
    }

    fn exchange(&mut self, fixture: &mut Fixture, id: i64, request: &Request) -> Reply {
        self.send(call(id, request));
        let message = self.receive(fixture);
        assert_eq!(message["id"], id);
        serde_json::from_value(message["result"]["structuredContent"].clone()).unwrap()
    }

    fn finish(&mut self, fixture: &mut Fixture, code: i32) -> Vec<u8> {
        self.input = None;
        let exit = fixture.pump(|| self.child.try_wait().unwrap());
        assert_eq!(exit.code(), Some(code));
        self.reader.take().unwrap().join().unwrap();
        let errors = self.errors.take().unwrap().join().unwrap();
        assert!(errors.len() <= 64 * 1024);
        errors
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.input = None;
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let Some(errors) = self.errors.take() {
            let _ = errors.join();
        }
    }
}

#[test]
#[ignore = "requires CT_MCP_TEST_CLI pointing to a freshly built console binary"]
fn actual_console_mcp_inspect_atomic_edit_retry_undo_and_eof_retirement() {
    // This opt-in case runs serially with its explicitly supplied child binary.
    let mut fixture = Fixture::new();
    let original = fixture.app.root_project().clone();
    let history = fixture.app.doc.editor.undo_id();
    let (pipe, token) = fixture.credentials();
    let mut console = Console::start(Some(&pipe), Some(&token));
    for message in ready() {
        console.send(message);
    }
    let initialized = console.receive(&mut fixture);
    assert_eq!(initialized["result"]["protocolVersion"], MCP_VERSION);
    console.send(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
    let tools = console.receive(&mut fixture);
    assert_eq!(tools["result"]["tools"][0]["name"], TOOL_NAME);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(info) = console.exchange(&mut fixture, 2, &inspect).result.unwrap()
    else {
        panic!("real console must inspect the UI-owned service")
    };
    assert_eq!(info.clips[0].id, U64(fixture.clip.0));
    let edit = Request {
        version: protocol::API_VERSION,
        sequence: U64(2),
        document: Some(info.document),
        command: Command::EditBatch {
            operations: vec![
                Edit::RenameClip {
                    clip: U64(fixture.clip.0),
                    name: Some("Console owned edit".into()),
                },
                Edit::AddMarker {
                    time: I64(ct_model::Time::from_millis(500).ticks()),
                    label: "Literal <&> marker".into(),
                },
                Edit::MoveClips {
                    clips: vec![U64(fixture.clip.0)],
                    delta: I64(ct_model::Time::from_millis(500).ticks()),
                },
                Edit::SplitClip {
                    clip: U64(fixture.clip.0),
                    time: I64(ct_model::Time::from_millis(1500).ticks()),
                },
                Edit::DeleteClips {
                    clips: vec![U64(fixture.clip.0)],
                },
            ],
        },
    };
    let edited = console.exchange(&mut fixture, 3, &edit);
    let Outcome::Edited {
        document,
        changed,
        operations,
    } = edited.result.clone().unwrap()
    else {
        panic!("real console must apply an atomic batch")
    };
    assert!(changed);
    assert_eq!(operations.len(), 5);
    let EditResult::SplitClip { created, .. } = &operations[3] else {
        panic!("the console must return the new split identity")
    };
    assert_eq!(created.len(), 1);
    let timeline = &fixture.app.root_project().timeline;
    assert!(timeline.find(fixture.clip).is_none());
    let right = timeline.clip(ct_model::ClipId(created[0].0)).unwrap();
    assert_eq!(right.start, ct_model::Time::from_millis(1500));
    assert_eq!(right.duration, ct_model::Time::from_millis(1000));
    assert_eq!(right.name.as_deref(), Some("Console owned edit"));
    assert_ne!(fixture.app.root_project(), &original);
    let edited_history = fixture.app.doc.editor.undo_id();
    assert_ne!(edited_history, history);
    assert_eq!(console.exchange(&mut fixture, 4, &edit), edited);
    assert_eq!(fixture.app.doc.editor.undo_id(), edited_history);
    let undone = console.exchange(
        &mut fixture,
        5,
        &Request {
            version: protocol::API_VERSION,
            sequence: U64(3),
            document: Some(document),
            command: Command::Undo {},
        },
    );
    assert!(matches!(
        undone.result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), history);
    let errors = console.finish(&mut fixture, 0);
    assert!(errors.is_empty());
    let began = std::time::Instant::now();
    while fixture.app.automation.view().enabled {
        crate::automation::tick(&mut fixture.app, &fixture.ctx);
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        thread::sleep(std::time::Duration::from_millis(2));
    }
    fixture.close();
}

#[test]
#[ignore = "requires CT_MCP_TEST_CLI pointing to a freshly built console binary"]
fn actual_console_mcp_missing_credentials_refuses_without_mutation() {
    let mut fixture = Fixture::new();
    let original = fixture.app.root_project().clone();
    let history = fixture.app.doc.editor.undo_id();
    let mut console = Console::start(None, None);
    let errors = console.finish(&mut fixture, 2);
    assert!(
        String::from_utf8(errors)
            .unwrap()
            .contains("credentials are required")
    );
    assert!(console.output.try_recv().is_err());
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.editor.undo_id(), history);
    assert!(fixture.app.automation.view().enabled);
    fixture.close();
}

#[path = "cli_process/annotation_create.rs"]
mod annotation_create;
