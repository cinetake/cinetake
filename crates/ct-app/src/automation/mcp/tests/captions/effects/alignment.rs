//! One authenticated edit/read loop and the existing generated M-frame route.
use super::*;
use crate::automation::protocol::CaptionAlignment;
use ct_model::annotation::HAlign;

#[test]
fn actual_mcp_alignment_read_set_retry_noop_stale_undo_reopen_and_literal_glyph_positions() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nM\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther cue\r\n";
    let source = fixture.path("alignment-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [192, 128];
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.style.text.font = "Segoe UI".into();
        cue.style.text.bold = true;
        cue.style.text.size = 24.0;
        cue.style.text.padding = 8.0;
        cue.style.text.line_height = 1.0;
        cue.style.margin = 8.0;
        cue.style.text.align = HAlign::Left;
        cue.style.text.color = [255, 0, 0, 255];
        cue.style.text.outline = None;
        cue.style.background = Some([0, 255, 0, 255]);
        cue.fade =
            Some(CaptionFade::with_durations(cue.end - cue.start, Time::ZERO, Time::ZERO).unwrap());
        cue.typewriter =
            Some(CaptionTypewriter::with_reveal_duration(cue.end - cue.start, Time::ZERO).unwrap());
    });
    let original = fixture.app.root_project().clone();
    let id = original.timeline.captions.cues[0].id;
    fixture.app.state.timeline.captions.selected = Some(id);
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    // Same generated192x128, bold24px M/8px padding+margin as the retained color
    // witness. Only glyph position is checked, with exact opaque red interiors.
    let gpu = ct_render::headless_device()
        .expect("GPU or software adapter for literal alignment witness");
    let left_frame = ct_engine::export::render_frame(
        fixture.app.root_project(),
        Time::from_millis(500),
        [192, 128],
        Some(&gpu),
    )
    .unwrap();
    fn ink_x(frame: &[u8]) -> (usize, usize) {
        assert_eq!(frame.len(), 192 * 128 * 4);
        let xs: Vec<_> = frame
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(at, pixel)| (*pixel == [255, 0, 0, 255]).then_some(at % 192))
            .collect();
        assert!(xs.len() >= 4, "bold M has literal foreground interiors");
        (*xs.iter().min().unwrap(), *xs.iter().max().unwrap())
    }
    let left = ink_x(&left_frame);
    assert!(left.1 < 96, "left glyph stays in left half: {left:?}");
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    fixture.own_worker(thread::spawn(move || {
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
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut fixture, &replies);
    let properties = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"]["properties"];
    assert!(
        properties["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_caption_alignment"))
    );
    assert_eq!(
        properties["alignment"]["enum"],
        json!(["left", "center", "right"])
    );
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let Outcome::Inspection(info) = exchange(&mut fixture, &send, &replies, inspect)
        .result
        .unwrap()
    else {
        panic!("current reference expected")
    };
    let initial = readback(&mut fixture, &send, &replies, 2, info.document);
    assert_eq!(initial.captions[0].alignment, Some(CaptionAlignment::Left));
    let stale = initial.document.clone();
    let set = command(
        3,
        initial.document,
        Command::EditBatch {
            operations: vec![protocol::Edit::SetCaptionAlignment {
                caption: U64(id.0),
                alignment: CaptionAlignment::Right,
            }],
        },
    );
    let reply = exchange(&mut fixture, &send, &replies, set.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("exact right alignment expected")
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::SetCaptionAlignment { caption: U64(id.0) }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected
        .timeline
        .captions
        .cue_mut(id)
        .unwrap()
        .style
        .text
        .align = HAlign::Right;
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "all other stored metadata/style/source fields remain exact"
    );
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, set),
        reply,
        "identical retry reuses the original single-edit receipt"
    );
    let changed = readback(&mut fixture, &send, &replies, 4, document);
    assert_eq!(changed.captions[0].alignment, Some(CaptionAlignment::Right));
    assert_eq!(changed.captions[0].colors, initial.captions[0].colors);
    assert_eq!(changed.captions[0].fade, initial.captions[0].fade);
    assert_eq!(
        changed.captions[0].typewriter,
        initial.captions[0].typewriter
    );
    let right_frame = ct_engine::export::render_frame(
        fixture.app.root_project(),
        Time::from_millis(500),
        [192, 128],
        Some(&gpu),
    )
    .unwrap();
    let right = ink_x(&right_frame);
    assert!(right.0 > 96, "right glyph stays in right half: {right:?}");
    assert!(
        right.0 > left.1 + 64,
        "same M actually moved: {left:?}->{right:?}"
    );
    let noop = command(
        5,
        changed.document,
        Command::EditBatch {
            operations: vec![protocol::Edit::SetCaptionAlignment {
                caption: U64(id.0),
                alignment: CaptionAlignment::Right,
            }],
        },
    );
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = exchange(&mut fixture, &send, &replies, noop)
        .result
        .unwrap()
    else {
        panic!("equal right alignment is an admitted no-op")
    };
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let current = readback(&mut fixture, &send, &replies, 6, document);
    let refused = command(
        7,
        stale,
        Command::EditBatch {
            operations: vec![protocol::Edit::SetCaptionAlignment {
                caption: U64(id.0),
                alignment: CaptionAlignment::Left,
            }],
        },
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, refused)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id()
        ),
        history
    );
    let saved = fixture.path("caption-alignment.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(8, current.document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one alignment edit Undo expected")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let restored = readback(&mut fixture, &send, &replies, 9, document);
    assert_eq!(restored.captions[0].alignment, Some(CaptionAlignment::Left));
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(fixture.app.state.timeline.captions.selected, Some(id));
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(
        (fixture.app.state.playhead, fixture.app.state.timeline.range),
        (playhead, range)
    );
    assert_eq!(std::fs::read(&source).unwrap(), imported.as_bytes());
    fixture.close();
}
