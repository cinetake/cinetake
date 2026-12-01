//! Accepted generated package values reach the shared frame-render uniform path.
use super::*;
use crate::automation::protocol::{
    ClipColorEffectInfo, ClipEffectRange, ClipEffectValue, DocumentRef, Edit, EditResult,
    Inspection,
};
use ct_model::{ClipSource, Project, custom_color::CustomColorPackage};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}

fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("fresh accepted color-effect inspection expected")
    };
    page
}

fn parameter(page: &Inspection, clip: U64, expected: &str) {
    let row = page.clips.iter().find(|row| row.id == clip).unwrap();
    let ClipColorEffectInfo::Parameters {
        enabled,
        declared_count,
        value_count,
        items,
        items_truncated,
    } = row.color_effect.as_ref().unwrap()
    else {
        panic!("raw accepted effect expected")
    };
    assert!(*enabled);
    assert_eq!(
        (*declared_count, *value_count, items.len(), *items_truncated),
        (U64(1), U64(1), 1, false)
    );
    let item = &items[0];
    assert_eq!(item.index, U64(0));
    assert_eq!(item.id.text, "strength");
    assert!(!item.id.truncated);
    assert_eq!(item.label.text, "Strength");
    assert!(!item.label.truncated);
    let ClipEffectRange::Finite { min, default, max } = &item.range else {
        panic!("finite saved declaration expected")
    };
    assert_eq!(
        [min.as_str(), default.as_str(), max.as_str()],
        ["0", "1", "1"]
    );
    let ClipEffectValue::Finite { value } = &item.value else {
        panic!("saved finite value expected")
    };
    assert_eq!(value.as_str(), expected);
}

fn half(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetClipColorParameter {
            clip,
            parameter: "strength".into(),
            value: serde_json::from_value(json!("0.5")).unwrap(),
        }],
    }
}

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}

fn pixels(project: &Project, red: u8) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Independent uniform result for literal Color[200,80,40,255]: strength1
    // keeps200; strength.5 yields100. Four interior pixels and fixed1byte/channel
    // tolerance are declared before execution; G/B/alpha remain80/40/255.
    for (x, y) in [(16usize, 12usize), (48, 12), (16, 36), (48, 36)] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        let expected = [red, 80, 40, 255];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "color uniform ({x},{y}): {actual:?} versus {expected:?}"
        );
    }
}

#[test]
fn actual_mcp_existing_color_parameter_read_edit_retry_undo_reopen_and_frame_uniforms() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("generated-strength.ctfx");
    let package_bytes = br#"{"version":1,"profile":"clip-color-v1","name":"Generated red strength","author":"Generated test fixture","license":"CC0-1.0","expression":"vec3f(rgb.r*p.x,rgb.g,rgb.b)","parameters":[{"id":"strength","label":"Strength","min":0,"default":1,"max":1}],"required_capabilities":["clip-color"]}"#;
    std::fs::write(&source, package_bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let package = CustomColorPackage::parse(package_bytes).unwrap();
    package.validate().unwrap();
    let clip_id = f.clip;
    f.app
        .edit("Accepted generated color package", |project| {
            project.settings.canvas = [64, 48];
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, clip_id);
            clip.source = ClipSource::Color([200, 80, 40, 255]);
            clip.duration = Time::from_millis(1000);
            clip.effects.custom_color = Some(package.defaults());
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![clip_id]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    pixels(&before, 200);
    let clip = U64(clip_id.0);
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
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
                |req| client.exchange(req),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    assert!(
        schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_clip_color_parameter"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_color_parameter")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["edit", "clip", "parameter", "value"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(rule["then"]["properties"]["parameter"]["maxLength"], 32);
    assert_eq!(rule["then"]["properties"]["value"]["type"], "string");
    assert_eq!(rule["then"]["properties"]["value"]["maxLength"], 64);
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    parameter(&initial, clip, "1");
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), before_history);
    let mut probe = request(sequence);
    probe.document = Some(initial.document.clone());
    probe.command = half(clip);
    for value in [json!(0.5), json!("0.50")] {
        let mut wire = call(101, &probe);
        wire["params"]["arguments"]["command"]["operations"][0]["value"] = value;
        send.send(lines(&[wire])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
        assert_eq!(f.app.root_project(), &before);
        assert_eq!(history(&f), before_history);
    }
    let change = next(&mut sequence, Some(&initial.document), half(clip));
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("existing strength value edit expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetClipColorParameter {
            clip,
            parameter: "strength".into()
        }]
    );
    let document = document.clone();
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0]
        .effects
        .custom_color
        .as_mut()
        .unwrap()
        .values[0] = 0.5;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only one declared parameter value changes"
    );
    let changed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    let noop = next(&mut sequence, Some(&document), half(clip));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), changed_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    parameter(&page, clip, "0.5");
    pixels(f.app.root_project(), 100);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one parameter Undo expected")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("accepted-strength-half.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), package_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    std::fs::remove_file(&source).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    pixels(reopened.root_project(), 100);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
