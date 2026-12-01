//! Authenticated magnifier metadata/history only; no cursor decode/render claim.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{Code, DocumentRef, Edit, EditResult};
use ct_model::{
    ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Project,
    cursor_effects::{ClickRings, CursorHighlight, CursorMagnify, CursorSpotlight},
    media::VideoStreamInfo,
};
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut r = request(*sequence);
    *sequence += 1;
    r.document = document.cloned();
    r.command = command;
    r
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn set(clip: U64) -> Edit {
    Edit::SetClipCursorMagnify {
        clip,
        cursor_radius_millipixels: U64(75_000),
        zoom_ppm: U64(2_500_000),
    }
}
fn edited(reply: &Reply, result: EditResult, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("magnify edit expected")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("ordinary history step expected")
    };
    document
}
#[test]
fn actual_mcp_cursor_magnify_set_read_noop_clear_retry_undo_redo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-magnify-screen.bin");
    let cursor = f.path("absent-magnify-cursor.ctcursor");
    let bytes = b"Owned declared metadata only; not decoded or cursor data.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    assert!(!cursor.exists());
    f.app.doc.editor.apply_untracked(|project| {
        project.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared screen".into(),
            cursor: Some(cursor.clone()),
            info: MediaInfo {
                duration: Time::from_millis(2000),
                container: "declared metadata".into(),
                file_size: bytes.len() as u64,
                is_still_image: false,
                audio: vec![],
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "not decoded".into(),
                    pixel_format: "not decoded".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(ct_model::media::stream_title::SCREEN.into()),
                }],
            },
            provenance: None,
        });
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        };
        clip.source_len = Some(Time::from_millis(2000));
        clip.cursor.smoothing = -0.0;
        clip.cursor.highlight = Some(CursorHighlight::default());
        clip.cursor.spotlight = Some(CursorSpotlight::default());
        clip.cursor.clicks = Some(ClickRings::default());
        clip.transform.position.set_at(Time(7), [12.0, 24.0], true);
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
    });
    let clip = U64(f.clip.0);
    f.app.set_selection(vec![f.clip]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(1), Time::from_millis(700)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0].cursor.magnify = Some(CursorMagnify {
        radius: 75.0,
        zoom: 2.5,
    });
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
                |request| client.exchange(request),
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
    assert_eq!(
        schema["properties"]["cursor_radius_millipixels"]["pattern"],
        "^(?:[89][0-9]{3}|[1-9][0-9]{4}|[1-5][0-9]{5}|600000)$"
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["if"]["properties"]["edit"]["const"] == "set_clip_cursor_magnify")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["edit", "clip", "cursor_radius_millipixels", "zoom_ppm"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(
        rule["then"]["properties"]["cursor_radius_millipixels"]["pattern"],
        "^(?:[2-9][0-9]{4}|[1-3][0-9]{5}|400000)$"
    );
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        serde_json::to_value(&initial.clips[0].cursor_magnify).unwrap(),
        json!({"state":"none"})
    );
    let missing = req(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipCursorMagnify { clip }],
        },
    );
    edited(
        &exchange(&mut f, &send, &replies, &missing),
        EditResult::ClearClipCursorMagnify { clip },
        false,
    );
    assert_eq!(history(&f), before_history);
    let change = req(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let document = edited(&reply, EditResult::SetClipCursorMagnify { clip }, true);
    assert_eq!(f.app.root_project(), &expected);
    let changed_history = history(&f);
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(
        serde_json::to_value(&page.clips[0].cursor_magnify).unwrap(),
        json!({"state":"saved","radius":"75","zoom":"2.5"})
    );
    let noop = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        EditResult::SetClipCursorMagnify { clip },
        false,
    );
    assert_eq!(history(&f), changed_history);
    let rollback = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::ClearClipCursorMagnify { clip },
                Edit::DeleteClips {
                    clips: vec![U64(u64::MAX)],
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let clear = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipCursorMagnify { clip }],
        },
    );
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(
        &clear_reply,
        EditResult::ClearClipCursorMagnify { clip },
        true,
    );
    assert_eq!(f.app.root_project(), &before);
    let cleared_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &change),
        reply,
        "old Set retry cannot revive removed magnify"
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), cleared_history);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = history_document(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &expected);
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    let document = history_document(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &before);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = history_document(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &expected);
    let path = f.path("cursor-magnify.ctproj");
    crate::automation::grant_save(&mut f.app, path.clone());
    let grants = req(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("owned save grant expected")
    };
    let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(&mut f, &send, &replies, &save).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(Project::load(&path).unwrap(), expected);
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert!(!cursor.exists());
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
