//! One generic browser finish through actual MCP and the existing frame renderer.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipDeviceFrame, ClipDeviceKind, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    ClipSource, Project,
    effects::{ColorAdjust, DeviceFrame, DeviceKind},
};

const SOURCE: [u8; 4] = [40, 80, 120, 255];
const BACKGROUND: [u8; 4] = [192, 16, 32, 255];

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let before = f.app.root_project().clone();
    let old_history = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(f), old_history, "saved generic-frame read is inert");
    page
}
fn setting(clip: U64, light: bool) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetClipDeviceFrame {
            clip,
            kind: ClipDeviceKind::Browser,
            light,
        }],
    }
}
fn clearing(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::ClearClipDeviceFrame { clip }],
    }
}
fn edited(reply: &Reply, changed: bool, result: EditResult) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual generic-frame edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn stored(page: &Inspection, clip: U64, expected: Option<bool>) {
    let value = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .device_frame
        .as_ref()
        .unwrap();
    if let Some(light) = expected {
        assert_eq!(
            value,
            &ClipDeviceFrame::Saved {
                kind: ClipDeviceKind::Browser,
                light
            }
        );
    } else {
        assert_eq!(value, &ClipDeviceFrame::None {});
    }
}
fn render(project: &Project) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [512, 384], None).unwrap();
    assert_eq!(frame.len(), 512 * 384 * 4);
    frame
}
fn literal(frame: &[u8], x: usize, y: usize, expected: [u8; 4]) {
    let offset = (y * 512 + x) * 4;
    let actual = &frame[offset..offset + 4];
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
        "generic browser({x},{y}):{actual:?} versus{expected:?}"
    );
}
fn pixels(frame: &[u8], finish: Option<bool>) {
    // Fixed before execution:512x384Color atscale.5=>screen[128,96]..[384,288].
    // Browserbar=.065*192=12.48px; (140,85) lies above arrows/addressfield,
    // away from the outline. The ct-draw DARK/LIGHT.bar colors are literal.
    // Mid-screen stays the source; the independent outside point stays canvas.
    literal(frame, 256, 192, SOURCE);
    literal(frame, 96, 64, BACKGROUND);
    literal(
        frame,
        140,
        85,
        match finish {
            None => BACKGROUND,
            Some(false) => [40, 41, 46, 255],
            Some(true) => [224, 226, 230, 255],
        },
    );
}

#[test]
fn actual_mcp_generic_device_frame_dark_light_read_retry_clear_undo_reopen_and_literal_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated generic-browser screen", |project| {
            project.settings.canvas = [512, 384];
            project.settings.background = BACKGROUND;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Color(SOURCE);
            clip.duration = Time::from_millis(1000);
            clip.transform.scale.value = 0.5;
            clip.name = Some("Saved generic-frame picture metadata".into());
            clip.effects.color = Some(ColorAdjust::NEUTRAL);
            clip.audio.volume.set_at(Time::from_millis(250), 0.75, true);
            clip.audio.fade_in = Time::from_millis(100);
            project.timeline.captions.add(
                Time::ZERO,
                Time::from_millis(100),
                "Outside sampled frame".into(),
            );
            project
                .timeline
                .add_marker(Time::from_millis(200), "Saved marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let baseline_frame = render(&before);
    pixels(&baseline_frame, None);
    let clip = U64(id.0);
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
    for name in ["set_clip_device_frame", "clear_clip_device_frame"] {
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
    }
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&initial, clip, None);
    assert_eq!(history(&f), before_history);
    let dark_request = next(&mut sequence, Some(&initial.document), setting(clip, false));
    let dark_wire = call(100, &dark_request);
    assert_eq!(
        dark_wire["params"]["arguments"]["command"]["operations"][0]["kind"],
        "browser"
    );
    assert_eq!(
        dark_wire["params"]["arguments"]["command"]["operations"][0]["light"],
        false
    );
    let dark_reply = exchange(&mut f, &send, &replies, &dark_request);
    let document = edited(&dark_reply, true, EditResult::SetClipDeviceFrame { clip });
    let mut dark = before.clone();
    dark.timeline.tracks[0].clips[0].effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Browser,
        light: false,
    });
    assert_eq!(
        f.app.root_project(),
        &dark,
        "only the generic frame slot changes"
    );
    let dark_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &dark_request), dark_reply);
    let noop = next(&mut sequence, Some(&document), setting(clip, false));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetClipDeviceFrame { clip },
    );
    assert_eq!(history(&f), dark_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some(false));
    let dark_frame = render(f.app.root_project());
    pixels(&dark_frame, Some(false));
    assert_ne!(
        dark_frame, baseline_frame,
        "the generic frame must visibly exist"
    );
    assert_eq!(
        dark_frame,
        render(&dark),
        "secondary ordinary model-reference parity"
    );
    let light_request = next(&mut sequence, Some(&page.document), setting(clip, true));
    let light_reply = exchange(&mut f, &send, &replies, &light_request);
    let document = edited(&light_reply, true, EditResult::SetClipDeviceFrame { clip });
    let mut light = before.clone();
    light.timeline.tracks[0].clips[0].effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Browser,
        light: true,
    });
    assert_eq!(f.app.root_project(), &light);
    let light_history = history(&f);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some(true));
    assert_eq!(page.document, document);
    let light_frame = render(f.app.root_project());
    pixels(&light_frame, Some(true));
    assert_ne!(
        light_frame, dark_frame,
        "the explicit light finish must be visible"
    );
    assert_eq!(light_frame, render(&light));
    let rollback = next(
        &mut sequence,
        Some(&page.document),
        Command::EditBatch {
            operations: vec![
                Edit::ClearClipDeviceFrame { clip },
                Edit::ClearClipDeviceFrame {
                    clip: U64(u64::MAX),
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &light);
    assert_eq!(history(&f), light_history);
    let stale = next(&mut sequence, Some(&initial.document), clearing(clip));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &light);
    assert_eq!(history(&f), light_history);
    let clear = next(&mut sequence, Some(&page.document), clearing(clip));
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(
        &clear_reply,
        true,
        EditResult::ClearClipDeviceFrame { clip },
    );
    assert_eq!(f.app.root_project(), &before);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = next(&mut sequence, Some(&document), clearing(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearClipDeviceFrame { clip },
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None);
    assert_eq!(render(f.app.root_project()), baseline_frame);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one frame Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &light);
    assert_eq!(f.app.doc.editor.undo_id(), light_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("frame Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &light);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("generic-browser-frame.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &light);
    assert_eq!(render(reopened.root_project()), light_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
