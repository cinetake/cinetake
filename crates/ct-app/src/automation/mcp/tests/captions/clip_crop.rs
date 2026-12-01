//! Actual approved still import -> typed MCP crop -> ordinary frame/history/save.
use super::*;
use crate::automation::protocol::{ClipCrop, DocumentRef, Edit, EditResult, I64, Inspection};
use ct_model::ClipId;
use std::time::{Duration, Instant};

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    send.send(lines(&[call(100, request)])).unwrap();
    typed(&answer(f, replies))
}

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
        panic!("fresh crop inspection expected")
    };
    page
}

fn stored_crop(page: &Inspection, clip: U64) -> [&str; 4] {
    let row = page.clips.iter().find(|row| row.id == clip).unwrap();
    let ClipCrop::Constant { value } = row.crop.as_ref().unwrap() else {
        panic!("saved constant crop expected")
    };
    std::array::from_fn(|index| value[index].as_str())
}

fn crop(clip: U64) -> Edit {
    Edit::SetClipCrop {
        clip,
        left_ppm: U64(500_000),
        top_ppm: U64(0),
        right_ppm: U64(0),
        bottom_ppm: U64(0),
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

fn bmp(path: &std::path::Path) {
    // 32x16,24bit BGR,96byte rows: no padding, external assets or decoder options.
    let mut bytes = vec![0_u8; 54 + 32 * 16 * 3];
    bytes[..2].copy_from_slice(b"BM");
    for (at, value) in [
        (2, 1590_u32),
        (10, 54),
        (14, 40),
        (18, 32),
        (22, 16),
        (34, 1536),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
    for y in 0..16 {
        for x in 0..32 {
            let at = 54 + (y * 32 + x) * 3;
            bytes[at..at + 3].copy_from_slice(if x < 16 { &[0, 0, 255] } else { &[255, 0, 0] });
        }
    }
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn actual_mcp_approved_bmp_crop_read_edit_pixels_retry_noop_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("approved-red-blue.bmp");
    bmp(&source);
    let source_bytes = std::fs::read(&source).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [32, 16];
        project.settings.background = [16, 24, 40, 255];
    });
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let track = U64(f.app.project().timeline.tracks[0].id.0);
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
    let edit_schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    assert!(
        edit_schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_clip_crop"))
    );
    let rule = edit_schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_crop")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!([
            "edit",
            "clip",
            "left_ppm",
            "top_ppm",
            "right_ppm",
            "bottom_ppm"
        ])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    let mut sequence = 1;
    let bootstrap = inspect(&mut f, &send, &replies, &mut sequence);
    // Existing visible review approval, programmatically invoked: wire never gets a path.
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let grant_req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grant_req)
        .result
        .unwrap()
    else {
        panic!("explicit generated-input grant expected")
    };
    let import_req = next(
        &mut sequence,
        Some(&bootstrap.document),
        Command::MediaImport { grant },
    );
    let Outcome::Import { job, .. } = exchange(&mut f, &send, &replies, &import_req)
        .result
        .unwrap()
    else {
        panic!("owned native import expected")
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "generated import must retire"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let imported = inspect(&mut f, &send, &replies, &mut sequence);
    let status_req = next(
        &mut sequence,
        Some(&imported.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } = exchange(&mut f, &send, &replies, &status_req)
        .result
        .unwrap()
    else {
        panic!("completed native import expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let start = Time::from_millis(2000) + Time(7);
    let place_req = next(
        &mut sequence,
        Some(&imported.document),
        Command::PlaceMedia {
            media,
            track,
            at: I64(start.ticks()),
        },
    );
    let Outcome::MediaPlaced {
        clip,
        start: got_start,
        duration,
        ..
    } = exchange(&mut f, &send, &replies, &place_req)
        .result
        .unwrap()
    else {
        panic!("approved picture placement expected")
    };
    assert_eq!(got_start, I64(start.ticks()));
    assert_eq!(duration, I64(Time::from_millis(5000).ticks()));
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(stored_crop(&initial, clip), ["0", "0", "0", "0"]);
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let gpu = ct_render::headless_device().expect("GPU or software adapter for crop frame");
    let at = start + Time::from_millis(500);
    let frame = ct_engine::export::render_frame(&before, at, [32, 16], Some(&gpu)).unwrap();
    for (x, expected) in [(8, [255, 0, 0, 255]), (24, [0, 0, 255, 255])] {
        let offset = (8 * 32 + x) * 4;
        assert_eq!(
            &frame[offset..offset + 4],
            &expected,
            "uncropped source x={x}"
        );
    }
    let mut malformed = request(sequence);
    malformed.document = Some(initial.document.clone());
    malformed.command = Command::EditBatch {
        operations: vec![crop(clip)],
    };
    let mut wire = call(101, &malformed);
    assert!(
        wire["params"]["arguments"]["command"]["operations"][0]
            .as_object_mut()
            .unwrap()
            .remove("bottom_ppm")
            .is_some()
    );
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), before_history);
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![crop(clip)],
        },
    );
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations: results,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one real crop edit expected")
    };
    assert_eq!(results, &vec![EditResult::SetClipCrop { clip }]);
    let document = document.clone();
    let mut expected = before.clone();
    let address = expected.timeline.find(ClipId(clip.0)).unwrap();
    expected.timeline.tracks[address.track].clips[address.index]
        .transform
        .crop
        .value = [0.5, 0.0, 0.0, 0.0];
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only saved crop.value changes"
    );
    let after_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    let noop = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![crop(clip)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), after_history);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(stored_crop(&page, clip), ["0.5", "0", "0", "0"]);
    let frame =
        ct_engine::export::render_frame(f.app.root_project(), at, [32, 16], Some(&gpu)).unwrap();
    for (x, expected) in [(8, [16, 24, 40, 255]), (24, [0, 0, 255, 255])] {
        let offset = (8 * 32 + x) * 4;
        assert_eq!(
            &frame[offset..offset + 4],
            &expected,
            "cropped source x={x}"
        );
    }
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one crop Undo expected")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("approved-bmp-crop.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
