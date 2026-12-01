//! Existing typed service with one literal generated-frame color witness.
use super::*;
use crate::automation::protocol::CaptionBackground;

#[test]
fn actual_mcp_caption_colors_retry_noop_transparent_undo_reopen_and_literal_frame_preserve_other_fields()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nM\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther cue\r\n";
    let source = fixture.path("color-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [192, 128];
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.style.text.bold = true;
        cue.style.text.size = 24.0;
        cue.style.text.padding = 8.0;
        cue.style.text.line_height = 1.0;
        cue.style.margin = 8.0;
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
    let tool = answer(&mut fixture, &replies);
    let properties = &tool["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"]["properties"];
    assert!(
        properties["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_caption_colors"))
    );
    assert_eq!(properties["foreground"]["minItems"], 4);
    assert_eq!(properties["foreground"]["maxItems"], 4);
    assert_eq!(properties["foreground"]["items"]["maximum"], 255);
    assert_eq!(properties["background"]["anyOf"][0]["type"], "null");
    assert_eq!(properties["background"]["anyOf"][1]["minItems"], 4);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(info) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("current reference expected");
    };
    let mut captions = request(2);
    captions.document = Some(info.document);
    captions.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 64,
    };
    send.send(lines(&[call(3, &captions)])).unwrap();
    let Outcome::CaptionInspection(page) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("accepted cue page expected");
    };
    assert_eq!(page.captions[0].id.0, id.0);
    let foreground = [255, 0, 0, 255];
    let background = [0, 255, 0, 255];
    let mut set = request(3);
    set.document = Some(page.document);
    set.command = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionColors {
            caption: U64(id.0),
            foreground,
            background: CaptionBackground::Rgba(background),
        }],
    };
    send.send(lines(&[call(4, &set)])).unwrap();
    let changed = typed(&answer(&mut fixture, &replies));
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("explicit caption colors expected");
    };
    assert_eq!(
        operations,
        &vec![protocol::EditResult::SetCaptionColors { caption: U64(id.0) }]
    );
    let mut expected = original.clone();
    let style = &mut expected.timeline.captions.cue_mut(id).unwrap().style;
    style.text.color = foreground;
    style.background = Some(background);
    assert_eq!(fixture.app.root_project(), &expected);
    // One real frame, generated Color + one active M cue, no media/device input.
    // Authored24px/8px padding/8px margin gives box top80,bottom120; this point
    // is inside the green fill and outside the centered glyph/rounded corners.
    let gpu =
        ct_render::headless_device().expect("GPU or software adapter for literal color witness");
    let frame = ct_engine::export::render_frame(
        fixture.app.root_project(),
        Time::from_millis(500),
        [192, 128],
        Some(&gpu),
    )
    .unwrap();
    assert_eq!(frame.len(), 192 * 128 * 4);
    let at = (100 * 192 + 20) * 4;
    assert_eq!(&frame[at..at + 4], &background);
    assert!(
        frame.as_chunks::<4>().0.contains(&foreground),
        "bold24px M must contain a literal foreground interior pixel"
    );
    let undo_id = fixture.app.doc.editor.undo_id();
    send.send(lines(&[call(5, &set)])).unwrap();
    assert_eq!(typed(&answer(&mut fixture, &replies)), changed);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let mut noop = set.clone();
    noop.sequence = U64(4);
    noop.document = Some(document.clone());
    send.send(lines(&[call(6, &noop)])).unwrap();
    let Outcome::Edited {
        document,
        changed: false,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("equal colors are a true no-op");
    };
    assert_eq!(fixture.app.doc.editor.undo_id(), undo_id);
    let saved = fixture.path("caption-colors.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut clear = request(5);
    clear.document = Some(document);
    clear.command = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionColors {
            caption: U64(id.0),
            foreground,
            background: CaptionBackground::None,
        }],
    };
    send.send(lines(&[call(7, &clear)])).unwrap();
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("explicit null removes only background");
    };
    let mut absent = expected.clone();
    absent
        .timeline
        .captions
        .cue_mut(id)
        .unwrap()
        .style
        .background = None;
    assert_eq!(fixture.app.root_project(), &absent);
    let mut transparent = request(6);
    transparent.document = Some(document);
    transparent.command = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionColors {
            caption: U64(id.0),
            foreground,
            background: CaptionBackground::Rgba([17, 19, 23, 0]),
        }],
    };
    send.send(lines(&[call(8, &transparent)])).unwrap();
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("transparent RGBA is present, not null");
    };
    let mut present = absent.clone();
    present
        .timeline
        .captions
        .cue_mut(id)
        .unwrap()
        .style
        .background = Some([17, 19, 23, 0]);
    assert_eq!(fixture.app.root_project(), &present);
    let mut undo = request(7);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    send.send(lines(&[call(9, &undo)])).unwrap();
    let Outcome::History {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("one transparent update Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &absent);
    let mut undo_clear = request(8);
    undo_clear.document = Some(document);
    undo_clear.command = Command::Undo {};
    send.send(lines(&[call(10, &undo_clear)])).unwrap();
    let Outcome::History {
        document,
        changed: true,
        ..
    } = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("one null update Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &expected);
    let mut undo_set = request(9);
    undo_set.document = Some(document);
    undo_set.command = Command::Undo {};
    send.send(lines(&[call(11, &undo_set)])).unwrap();
    assert!(matches!(
        typed(&answer(&mut fixture, &replies)).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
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
