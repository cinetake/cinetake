use std::io::Cursor;

use super::*;
use crate::automation::protocol::{Capabilities, Code, Command, Failure, Outcome, U64};

#[cfg(windows)]
mod captions;
#[cfg(windows)]
mod cli_process;

fn initialization(version: &str) -> Value {
    json!({"jsonrpc":"2.0","id":"init","method":"initialize","params":{
        "protocolVersion":version,"capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}})
}

fn ready() -> Vec<Value> {
    vec![
        initialization(MCP_VERSION),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ]
}

fn request(sequence: u64) -> Request {
    Request {
        version: protocol::API_VERSION,
        sequence: U64(sequence),
        document: None,
        command: Command::Capabilities {},
    }
}

fn call(id: i64, request: &Request) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":TOOL_NAME,"arguments":request}})
}

fn lines(values: &[Value]) -> Vec<u8> {
    let mut result = Vec::new();
    for value in values {
        result.extend(serde_json::to_vec(value).unwrap());
        result.push(b'\n');
    }
    result
}

fn replies(bytes: &[u8]) -> Vec<Value> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect()
}

#[test]
fn lifecycle_negotiation_fixed_tool_and_ping_are_local() {
    let messages = vec![
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
        initialization("another-supported-client-version"),
        json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":4,"method":"resources/list"}),
    ];
    let mut output = Vec::new();
    serve(Cursor::new(lines(&messages)), &mut output, |_| {
        panic!("local protocol must not dispatch")
    })
    .unwrap();
    let replies = replies(&output);
    assert_eq!(replies.len(), 6);
    assert_eq!(replies[0]["error"]["code"], -32002);
    assert_eq!(replies[1]["result"]["protocolVersion"], MCP_VERSION);
    assert_eq!(replies[1]["result"]["serverInfo"]["name"], ct_brand::APP_ID);
    assert_eq!(
        replies[1]["result"]["capabilities"],
        json!({"tools":{"listChanged":false}})
    );
    assert_eq!(replies[2]["result"], json!({}));
    assert_eq!(replies[3]["error"]["code"], -32002);
    assert_eq!(replies[4]["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(replies[4]["result"]["tools"][0]["name"], TOOL_NAME);
    assert_eq!(replies[5]["error"]["code"], -32601);
}

#[test]
fn typed_exact_retry_and_large_sequence_are_forwarded_without_rewrite() {
    let request = request(u64::MAX);
    let expected = serde_json::to_vec(&request).unwrap();
    let mut messages = ready();
    messages.extend([call(1, &request), call(2, &request)]);
    let mut seen = Vec::new();
    let mut output = Vec::new();
    serve(Cursor::new(lines(&messages)), &mut output, |bytes| {
        seen.push(bytes.to_vec());
        Ok(serde_json::to_vec(&Reply {
            sequence: request.sequence,
            result: Ok(Outcome::Capabilities(Capabilities::default())),
        })
        .unwrap())
    })
    .unwrap();
    assert_eq!(seen, vec![expected.clone(), expected]);
    let replies = replies(&output);
    for reply in &replies[1..] {
        assert_eq!(reply["result"]["isError"], false);
        assert_eq!(
            reply["result"]["structuredContent"]["sequence"],
            "18446744073709551615"
        );
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(text).unwrap(),
            reply["result"]["structuredContent"]
        );
    }
}

#[test]
fn malformed_batch_notification_and_duplicate_arguments_never_dispatch() {
    let mut input = lines(&ready());
    input.extend_from_slice(b"{\n[]\n");
    let mut invalid = call(2, &request(1));
    invalid["params"]["name"] = json!("not_the_tool");
    input.extend(lines(&[invalid]));
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"params\":{}}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"automation_command\",\"arguments\":{\"version\":1,\"sequence\":\"1\",\"sequence\":\"2\",\"command\":{\"command\":\"capabilities\"}}}}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}\n");
    let mut output = Vec::new();
    serve(Cursor::new(input), &mut output, |_| {
        panic!("invalid request dispatched")
    })
    .unwrap();
    let replies = replies(&output);
    assert_eq!(replies.len(), 6);
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!(replies[2]["error"]["code"], -32600);
    assert_eq!(replies[3]["error"]["code"], -32602);
    assert_eq!(replies[4]["error"]["code"], -32602);
    assert_eq!(replies[5]["error"]["code"], -32600);
}

#[test]
fn input_bounds_utf8_and_eof_are_bounded_without_dispatch() {
    for (input, code) in [
        (vec![b'x'; MAX_LINE_BYTES + 2], -32600),
        (vec![0xff, b'\n'], -32700),
        (
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}".to_vec(),
            -32700,
        ),
    ] {
        let mut output = Vec::new();
        serve(Cursor::new(input), &mut output, |_| {
            panic!("invalid request dispatched")
        })
        .unwrap();
        assert_eq!(replies(&output)[0]["error"]["code"], code);
        assert!(output.len() < 1024);
    }
    let mut output = Vec::new();
    serve(Cursor::new(Vec::<u8>::new()), &mut output, |_| {
        panic!("EOF dispatched")
    })
    .unwrap();
    assert!(output.is_empty());
}

#[test]
fn service_failure_is_structured_and_connection_failure_never_retries() {
    let mut messages = ready();
    messages.push(call(1, &request(1)));
    let mut output = Vec::new();
    serve(Cursor::new(lines(&messages)), &mut output, |_| {
        Ok(serde_json::to_vec(&Reply {
            sequence: U64(1),
            result: Err(Failure::new(Code::Locked, "locked")),
        })
        .unwrap())
    })
    .unwrap();
    let response = replies(&output).pop().unwrap();
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(
        response["result"]["structuredContent"]["result"]["Err"]["code"],
        "locked"
    );
    messages.push(call(2, &request(2)));
    for fault in 0..3 {
        let mut count = 0;
        let mut output = Vec::new();
        serve(Cursor::new(lines(&messages)), &mut output, |_| {
            count += 1;
            match fault {
                0 => Err(io::Error::other(
                    "sensitive transport details must not escape",
                )),
                1 => Ok(serde_json::to_vec(&Reply {
                    sequence: U64(2),
                    result: Err(Failure::new(Code::Locked, "locked")),
                })
                .unwrap()),
                _ => Ok(vec![b'x'; protocol::MAX_REPLY_BYTES + 1]),
            }
        })
        .unwrap();
        assert_eq!(count, 1);
        let replies = replies(&output);
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[1]["result"]["isError"], true);
        assert!(
            !String::from_utf8(output)
                .unwrap()
                .contains("sensitive transport details")
        );
    }
}
#[cfg(windows)]
mod pipe;

#[test]
fn recording_requests_and_states_use_the_existing_serial_transport() {
    use crate::automation::protocol::RecordingState;

    let commands = [
        Command::RecordStart {
            grant: U64(u64::MAX),
        },
        Command::RecordStart {
            grant: U64(u64::MAX),
        },
        Command::RecordSetPaused {
            recording: U64(u64::MAX),
            paused: true,
        },
        Command::RecordStop {
            recording: U64(u64::MAX),
        },
        Command::RecordStatus {
            recording: U64(u64::MAX),
        },
    ];
    let sequences = [1, 1, 2, 3, 4];
    let states = [
        RecordingState::Queued,
        RecordingState::Queued,
        RecordingState::Paused,
        RecordingState::Retiring,
        RecordingState::Importing,
    ];
    let requests: Vec<_> = commands
        .into_iter()
        .zip(sequences)
        .map(|(command, sequence)| Request {
            command,
            ..request(sequence)
        })
        .collect();
    let mut messages = ready();
    messages.push(json!({"jsonrpc":"2.0","id":"list","method":"tools/list"}));
    for (index, request) in requests.iter().enumerate() {
        messages.push(call(index as i64, request));
    }
    let mut seen = Vec::new();
    let mut output = Vec::new();
    serve(Cursor::new(lines(&messages)), &mut output, |bytes| {
        let index = seen.len();
        seen.push(bytes.to_vec());
        Ok(serde_json::to_vec(&Reply {
            sequence: requests[index].sequence,
            result: Ok(Outcome::Recording {
                recording: U64(u64::MAX),
                state: states[index],
            }),
        })
        .unwrap())
    })
    .unwrap();
    let expected: Vec<_> = requests
        .iter()
        .map(|request| serde_json::to_vec(request).unwrap())
        .collect();
    assert_eq!(seen, expected);
    let replies = replies(&output);
    let schema = &replies[1]["result"]["tools"][0]["inputSchema"]["properties"]["command"];
    assert_eq!(schema["properties"]["paused"]["type"], "boolean");
    let advertised = schema["properties"]["command"]["enum"].as_array().unwrap();
    for name in [
        "record_start",
        "record_set_paused",
        "record_stop",
        "record_status",
    ] {
        assert_eq!(advertised.contains(&json!(name)), cfg!(windows));
    }
    assert_eq!(replies.len(), 7);
    for (reply, state) in replies[2..].iter().zip(states) {
        assert_eq!(reply["result"]["isError"], false);
        let result = &reply["result"]["structuredContent"]["result"]["Ok"];
        assert_eq!(result["kind"], "recording");
        assert_eq!(result["recording"], "18446744073709551615");
        assert_eq!(result["state"], serde_json::to_value(state).unwrap());
    }
}
