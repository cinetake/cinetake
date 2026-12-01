//! Exact-color ChromaKey through actual authenticated MCP and the shared renderer.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipChromaKey, DocumentRef, Edit, EditResult, Inspection};
use ct_model::{
    Clip, ClipSource, Project,
    effects::{ChromaKey, ColorAdjust},
};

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
    let project = f.app.root_project().clone();
    let old_history = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), old_history, "raw chroma-key read is inert");
    page
}
fn setting(clip: U64) -> Edit {
    Edit::SetClipChromaKey {
        clip,
        color: [0, 255, 0],
        tolerance_ppm: U64(100_000),
        softness_ppm: U64(100_000),
        despill_ppm: U64(0),
    }
}
fn batch(clips: [U64; 2], clear: bool) -> Command {
    Command::EditBatch {
        operations: clips
            .into_iter()
            .map(|clip| {
                if clear {
                    Edit::ClearClipChromaKey { clip }
                } else {
                    setting(clip)
                }
            })
            .collect(),
    }
}
fn edited(reply: &Reply, changed: bool, clips: [U64; 2], clear: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual chroma-key edit expected");
    };
    assert_eq!(*actual, changed);
    let expected: Vec<_> = clips
        .into_iter()
        .map(|clip| {
            if clear {
                EditResult::ClearClipChromaKey { clip }
            } else {
                EditResult::SetClipChromaKey { clip }
            }
        })
        .collect();
    assert_eq!(operations, &expected);
    document.clone()
}
fn stored(page: &Inspection, clips: [U64; 2], present: bool) {
    for id in clips {
        let state = page
            .clips
            .iter()
            .find(|row| row.id == id)
            .unwrap()
            .chroma_key
            .as_ref()
            .unwrap();
        if present {
            let ClipChromaKey::Finite {
                color,
                tolerance,
                softness,
                despill,
            } = state
            else {
                panic!("saved finite chroma key expected");
            };
            assert_eq!(*color, [0, 255, 0]);
            assert_eq!(
                [tolerance.as_str(), softness.as_str(), despill.as_str()],
                ["0.1", "0.1", "0"]
            );
        } else {
            assert_eq!(state, &ClipChromaKey::None {});
        }
    }
}
fn pixels(project: &Project, time: Time, expected: [u8; 4]) {
    let frame = ct_engine::export::render_frame(project, time, [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Fixed before execution: exact Green key =>d0/alpha0 reveals red canvas;
    // pure Blue lies outside tolerance.1+softness.1 and despill0 keeps it Blue.
    // The existing YCC roundtrip is allowed1byte/channel at4interior probes.
    for (x, y) in [(16usize, 12usize), (48, 12), (16, 36), (48, 36)] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "chroma-key ({x},{y}) at{time:?}: {actual:?} versus{expected:?}"
        );
    }
}
fn pictures(project: &Project, keyed: bool) {
    pixels(
        project,
        Time::from_millis(500),
        if keyed {
            [192, 16, 32, 255]
        } else {
            [0, 255, 0, 255]
        },
    );
    pixels(project, Time::from_millis(1500), [0, 0, 255, 255]);
}

#[test]
fn actual_mcp_chroma_key_matching_nonmatching_read_retry_clear_undo_reopen_and_literal_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let mut second = None;
    f.app
        .edit("Generated exact-color key pictures", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = [192, 16, 32, 255];
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, first);
            clip.source = ClipSource::Color([0, 255, 0, 255]);
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Saved matching color".into());
            clip.effects.color = Some(ColorAdjust::NEUTRAL);
            clip.audio.volume.set_at(Time::from_millis(250), 0.75, true);
            clip.audio.fade_in = Time::from_millis(100);
            let mut blue = Clip::new(
                Time::from_millis(1000),
                Time::from_millis(1000),
                ClipSource::Color([0, 0, 255, 255]),
                Time::ZERO,
                None,
            );
            blue.name = Some("Saved nonmatching color".into());
            second = Some(project.timeline.insert_clip(0, blue)?);
            project.timeline.captions.add(
                Time::ZERO,
                Time::from_millis(100),
                "Outside sampled frames".into(),
            );
            project
                .timeline
                .add_marker(Time::from_millis(250), "Saved marker");
            Ok(())
        })
        .unwrap();
    let clips = [U64(first.0), U64(second.unwrap().0)];
    f.app.set_selection(vec![first]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    pictures(&before, false);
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
    for name in ["set_clip_chroma_key", "clear_clip_chroma_key"] {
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
    stored(&initial, clips, false);
    assert_eq!(history(&f), before_history);
    let set_request = next(&mut sequence, Some(&initial.document), batch(clips, false));
    let set_reply = exchange(&mut f, &send, &replies, &set_request);
    let set_document = edited(&set_reply, true, clips, false);
    let mut keyed = before.clone();
    for clip in &mut keyed.timeline.tracks[0].clips {
        clip.effects.chroma_key = Some(ChromaKey {
            color: [0, 255, 0],
            tolerance: 0.1,
            softness: 0.1,
            despill: 0.0,
        });
    }
    assert_eq!(
        f.app.root_project(),
        &keyed,
        "only the two explicitly named key slots change"
    );
    let keyed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set_request), set_reply);
    assert_eq!(
        history(&f),
        keyed_history,
        "exact retry is not a second edit"
    );
    let noop = next(&mut sequence, Some(&set_document), batch(clips, false));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        clips,
        false,
    );
    assert_eq!(history(&f), keyed_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clips, true);
    pictures(f.app.root_project(), true);
    let rollback = next(
        &mut sequence,
        Some(&page.document),
        Command::EditBatch {
            operations: vec![
                Edit::ClearClipChromaKey { clip: clips[0] },
                setting(U64(u64::MAX)),
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &keyed);
    assert_eq!(history(&f), keyed_history);
    let stale = next(&mut sequence, Some(&initial.document), batch(clips, true));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &keyed);
    assert_eq!(history(&f), keyed_history);
    let clear = next(&mut sequence, Some(&page.document), batch(clips, true));
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let clear_document = edited(&clear_reply, true, clips, true);
    assert_eq!(f.app.root_project(), &before);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = next(&mut sequence, Some(&clear_document), batch(clips, true));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        clips,
        true,
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clips, false);
    pictures(f.app.root_project(), false);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one paired Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &keyed);
    assert_eq!(f.app.doc.editor.undo_id(), keyed_history.1);
    pictures(f.app.root_project(), true);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("paired Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &keyed);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("exact-chroma-key.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &keyed);
    pictures(reopened.root_project(), true);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
