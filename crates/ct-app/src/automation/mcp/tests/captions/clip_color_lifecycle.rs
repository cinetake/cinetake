//! Accepted effect enable/disable/remove use the existing service and frame path.
use super::*;
use crate::automation::protocol::{
    ClipColorEffectInfo, ClipEffectValue, DocumentRef, Edit, EditResult, Inspection,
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
        panic!("fresh color lifecycle inspection expected")
    };
    page
}

fn stored(page: &Inspection, clip: U64, expected: Option<bool>) {
    let state = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .color_effect
        .as_ref()
        .unwrap();
    if let Some(expected) = expected {
        let ClipColorEffectInfo::Parameters {
            enabled,
            declared_count,
            value_count,
            items,
            items_truncated,
        } = state
        else {
            panic!("saved effect expected")
        };
        assert_eq!(*enabled, expected);
        assert_eq!(
            (*declared_count, *value_count, items.len(), *items_truncated),
            (U64(1), U64(1), 1, false)
        );
        assert_eq!(items[0].id.text, "strength");
        let ClipEffectValue::Finite { value } = &items[0].value else {
            panic!("unchanged saved parameter expected")
        };
        assert_eq!(value.as_str(), "0.5");
    } else {
        assert_eq!(state, &ClipColorEffectInfo::None {});
    }
}

fn enabled(clip: U64, enabled: bool) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetClipColorEnabled { clip, enabled }],
    }
}

fn remove(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::RemoveClipColorEffect { clip }],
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
    // Independently fixed before runtime: Color[200,80,40,255] with accepted
    // rgb.r*p.x at strength.5 gives red100; disabled/removed gives red200.
    // Same four interior points and1byte/channel bound as the retained uniform case.
    for (x, y) in [(16usize, 12usize), (48, 12), (16, 36), (48, 36)] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        let expected = [red, 80, 40, 255];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "lifecycle ({x},{y}): {actual:?} versus {expected:?}"
        );
    }
}

#[test]
fn actual_mcp_existing_effect_disable_enable_remove_retry_undo_reopen_and_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("generated-lifecycle.ctfx");
    let bytes = br#"{"version":1,"profile":"clip-color-v1","name":"Generated lifecycle","author":"Generated test fixture","license":"CC0-1.0","expression":"vec3f(rgb.r*p.x,rgb.g,rgb.b)","parameters":[{"id":"strength","label":"Strength","min":0,"default":0.5,"max":1}],"required_capabilities":["clip-color"]}"#;
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let package = CustomColorPackage::parse(bytes).unwrap();
    package.validate().unwrap();
    let clip_id = f.clip;
    f.app
        .edit("Accepted generated effect lifecycle", |project| {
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
    pixels(&before, 100);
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
    for name in ["set_clip_color_enabled", "remove_clip_color_effect"] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
        let rule = schema["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == name)
            .unwrap();
        assert_eq!(rule["then"]["additionalProperties"], false);
        if name == "set_clip_color_enabled" {
            assert_eq!(rule["then"]["required"], json!(["edit", "clip", "enabled"]));
            assert_eq!(rule["then"]["properties"]["enabled"]["type"], "boolean");
        } else {
            assert_eq!(rule["then"]["required"], json!(["edit", "clip"]));
        }
    }
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&initial, clip, Some(true));
    let mut probe = request(sequence);
    probe.document = Some(initial.document.clone());
    probe.command = enabled(clip, false);
    let mut wire = call(101, &probe);
    wire["params"]["arguments"]["command"]["operations"][0]["enabled"] = json!("false");
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), before_history);
    let disable = next(&mut sequence, Some(&initial.document), enabled(clip, false));
    let disabled_reply = exchange(&mut f, &send, &replies, &disable);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = disabled_reply.result.as_ref().unwrap()
    else {
        panic!("explicit disable expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetClipColorEnabled {
            clip,
            enabled: false
        }]
    );
    let document = document.clone();
    let mut disabled = before.clone();
    disabled.timeline.tracks[0].clips[0]
        .effects
        .custom_color
        .as_mut()
        .unwrap()
        .enabled = false;
    assert_eq!(f.app.root_project(), &disabled, "only enabled changes");
    let disabled_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &disable), disabled_reply);
    let noop = next(&mut sequence, Some(&document), enabled(clip, false));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), disabled_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some(false));
    pixels(f.app.root_project(), 200);
    let enable = next(&mut sequence, Some(&page.document), enabled(clip, true));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = exchange(&mut f, &send, &replies, &enable).result.unwrap()
    else {
        panic!("explicit enable expected")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipColorEnabled {
            clip,
            enabled: true
        }]
    );
    assert_eq!(
        f.app.root_project(),
        &before,
        "enable retains exact package and values"
    );
    let enabled_history = history(&f);
    pixels(f.app.root_project(), 100);
    let remove_req = next(&mut sequence, Some(&document), remove(clip));
    let removed_reply = exchange(&mut f, &send, &replies, &remove_req);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = removed_reply.result.as_ref().unwrap()
    else {
        panic!("explicit remove expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::RemoveClipColorEffect { clip }]
    );
    let document = document.clone();
    let mut removed = before.clone();
    removed.timeline.tracks[0].clips[0].effects.custom_color = None;
    assert_eq!(f.app.root_project(), &removed, "only the slot is removed");
    let removed_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &remove_req),
        removed_reply
    );
    let noop = next(&mut sequence, Some(&document), remove(clip));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), removed_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None);
    pixels(f.app.root_project(), 200);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one removal Undo expected")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), enabled_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("removal Redo expected")
    };
    assert_eq!(f.app.root_project(), &removed);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("restored-accepted-effect.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    std::fs::remove_file(&source).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &before);
    pixels(reopened.root_project(), 100);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
