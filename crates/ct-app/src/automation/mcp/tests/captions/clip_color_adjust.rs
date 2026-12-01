//! Built-in ColorAdjust through actual authenticated MCP and shared frame rendering.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipColorAdjust, DocumentRef, Edit, EditResult, I64, Inspection,
};
use ct_model::{ClipSource, Project, effects::ColorAdjust};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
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
    assert_eq!(
        history(f),
        old_history,
        "saved color inspection must be inert"
    );
    page
}
fn set(clip: U64, brightness: i64) -> Edit {
    Edit::SetClipColorAdjust {
        clip,
        brightness_milli: I64(brightness),
        contrast_milli: I64(0),
        saturation_milli: I64(0),
        temperature_milli: I64(0),
        gamma_milli: U64(1000),
    }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn edited(reply: &Reply, changed: bool, result: EditResult) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual color edit result expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn stored(page: &Inspection, clip: U64, brightness: Option<&str>) {
    let state = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .color_adjust
        .as_ref()
        .unwrap();
    if let Some(value) = brightness {
        let ClipColorAdjust::Finite {
            brightness,
            contrast,
            saturation,
            temperature,
            gamma,
        } = state
        else {
            panic!("saved finite built-in color adjustment expected");
        };
        assert_eq!(
            [
                brightness.as_str(),
                contrast.as_str(),
                saturation.as_str(),
                temperature.as_str(),
                gamma.as_str()
            ],
            [value, "0", "0", "0", "1"]
        );
    } else {
        assert_eq!(state, &ClipColorAdjust::None {});
    }
}
fn pixels(project: &Project, expected: [u8; 4]) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Frozen before execution, independently of a production sampler:
    // gamma-encoded Color[40,80,120], no contrast/saturation/temperature, gamma1.
    // Neutral is unchanged; brightness.25 adds63.75UNORM levels =>[104,144,184].
    // Four interior probes, fixed1byte/channel bound; no clipping/alpha/codec claim.
    for (x, y) in [(16usize, 12usize), (48, 12), (16, 36), (48, 36)] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "built-in color ({x},{y}): {actual:?} versus {expected:?}"
        );
    }
}

#[test]
fn actual_mcp_builtin_color_adjust_read_set_noop_retry_clear_undo_reopen_and_literal_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let clip_id = f.clip;
    f.app
        .edit("Generated built-in color source", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = [0, 0, 0, 255];
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, clip_id);
            clip.source = ClipSource::Color([40, 80, 120, 255]);
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Unchanged authored picture metadata".into());
            clip.audio.volume.set_at(Time::from_millis(250), 0.75, true);
            clip.audio.fade_in = Time::from_millis(100);
            project.timeline.captions.add(
                Time::ZERO,
                Time::from_millis(100),
                "Outside sampled frame".into(),
            );
            project
                .timeline
                .add_marker(Time::from_millis(200), "Unchanged marker");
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
    pixels(&before, [40, 80, 120, 255]);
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
    for name in ["set_clip_color_adjust", "clear_clip_color_adjust"] {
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
    let neutral_request = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![set(clip, 0)]),
    );
    let reply = exchange(&mut f, &send, &replies, &neutral_request);
    let neutral_document = edited(&reply, true, EditResult::SetClipColorAdjust { clip });
    let mut neutral = before.clone();
    neutral.timeline.tracks[0].clips[0].effects.color = Some(ColorAdjust::NEUTRAL);
    assert_eq!(
        f.app.root_project(),
        &neutral,
        "neutral Some is explicit saved state, distinct from Clear"
    );
    pixels(&neutral, [40, 80, 120, 255]);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("0"));
    assert_eq!(page.document, neutral_document);
    let bright_request = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![set(clip, 250)]),
    );
    let bright_reply = exchange(&mut f, &send, &replies, &bright_request);
    let bright_document = edited(&bright_reply, true, EditResult::SetClipColorAdjust { clip });
    let mut bright = before.clone();
    bright.timeline.tracks[0].clips[0].effects.color = Some(ColorAdjust {
        brightness: 0.25,
        ..ColorAdjust::NEUTRAL
    });
    assert_eq!(
        f.app.root_project(),
        &bright,
        "only the built-in color slot changes"
    );
    let bright_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &bright_request),
        bright_reply
    );
    assert_eq!(
        history(&f),
        bright_history,
        "exact retry cannot create a second edit"
    );
    let noop = next(
        &mut sequence,
        Some(&bright_document),
        batch(vec![set(clip, 250)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetClipColorAdjust { clip },
    );
    assert_eq!(history(&f), bright_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("0.25"));
    pixels(f.app.root_project(), [104, 144, 184, 255]);
    let rollback = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![
            set(clip, -250),
            Edit::ClearClipColorAdjust {
                clip: U64(u64::MAX),
            },
        ]),
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &bright);
    assert_eq!(history(&f), bright_history);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::ClearClipColorAdjust { clip }]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &bright);
    assert_eq!(history(&f), bright_history);
    let clear = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![Edit::ClearClipColorAdjust { clip }]),
    );
    let cleared_reply = exchange(&mut f, &send, &replies, &clear);
    let cleared_document = edited(
        &cleared_reply,
        true,
        EditResult::ClearClipColorAdjust { clip },
    );
    assert_eq!(f.app.root_project(), &before);
    let cleared_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), cleared_reply);
    let noop = next(
        &mut sequence,
        Some(&cleared_document),
        batch(vec![Edit::ClearClipColorAdjust { clip }]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearClipColorAdjust { clip },
    );
    assert_eq!(history(&f), cleared_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None);
    pixels(f.app.root_project(), [40, 80, 120, 255]);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &bright);
    assert_eq!(f.app.doc.editor.undo_id(), bright_history.1);
    pixels(f.app.root_project(), [104, 144, 184, 255]);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &bright);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("builtin-color-adjust.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &bright);
    pixels(reopened.root_project(), [104, 144, 184, 255]);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
