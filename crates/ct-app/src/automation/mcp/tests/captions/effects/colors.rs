//! Fresh read/modify/read retains the explicitly read other color, no render work.
use super::*;
use crate::automation::protocol::{CaptionBackground, CaptionColorsInfo};

#[test]
fn actual_mcp_colors_read_set_fresh_other_color_stale_ref_undo_and_reopen_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let imported = "WEBVTT\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nLiteral <caption>界\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther caption\r\n";
    let source = fixture.path("colors-readback-import.vtt");
    std::fs::write(&source, imported.as_bytes()).unwrap();
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline.captions = ct_model::captions::CaptionTrack::parse(
            imported,
            ct_model::captions::CaptionFormat::WebVtt,
        )
        .unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.style.text.bold = true;
        cue.style.text.color = [21, 34, 55, 89];
        cue.style.background = Some([17, 19, 23, 0]);
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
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
        panic!("current reference expected");
    };
    let initial = readback(&mut fixture, &send, &replies, 2, info.document);
    assert_eq!(initial.captions[0].id.0, id.0);
    let colors = initial.captions[0].colors.unwrap();
    assert_eq!(
        colors,
        CaptionColorsInfo {
            foreground: [21, 34, 55, 89],
            background: CaptionBackground::Rgba([17, 19, 23, 0])
        }
    );
    let stale = initial.document.clone();
    let foreground = [200, 100, 50, 255];
    let edit = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionColors {
            caption: U64(id.0),
            foreground,
            background: colors.background,
        }],
    };
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(3, initial.document, edit),
    )
    .result
    .unwrap()
    else {
        panic!("fresh read-modify-write expected");
    };
    let changed = readback(&mut fixture, &send, &replies, 4, document);
    let changed_colors = changed.captions[0].colors.unwrap();
    assert_eq!(
        changed_colors,
        CaptionColorsInfo {
            foreground,
            background: colors.background
        }
    );
    assert_eq!(changed.captions[0].fade, initial.captions[0].fade);
    assert_eq!(
        changed.captions[0].typewriter,
        initial.captions[0].typewriter
    );
    let mut expected = original.clone();
    expected
        .timeline
        .captions
        .cue_mut(id)
        .unwrap()
        .style
        .text
        .color = foreground;
    assert_eq!(
        fixture.app.root_project(),
        &expected,
        "the read transparent background and all unrelated metadata stay exact"
    );
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
    );
    let stale_edit = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionColors {
            caption: U64(id.0),
            foreground: [1, 2, 3, 4],
            background: CaptionBackground::None,
        }],
    };
    assert_eq!(
        exchange(&mut fixture, &send, &replies, command(5, stale, stale_edit))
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
    let saved = fixture.path("caption-colors-readback.ctproj");
    fixture.app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    let clear_background = Command::EditBatch {
        operations: vec![protocol::Edit::SetCaptionColors {
            caption: U64(id.0),
            foreground: changed_colors.foreground,
            background: CaptionBackground::None,
        }],
    };
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(6, changed.document, clear_background),
    )
    .result
    .unwrap()
    else {
        panic!("explicit null with current foreground expected");
    };
    let absent = readback(&mut fixture, &send, &replies, 7, document);
    assert_eq!(
        absent.captions[0].colors,
        Some(CaptionColorsInfo {
            foreground,
            background: CaptionBackground::None
        })
    );
    let mut no_background = expected.clone();
    no_background
        .timeline
        .captions
        .cue_mut(id)
        .unwrap()
        .style
        .background = None;
    assert_eq!(fixture.app.root_project(), &no_background);
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(8, absent.document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one background edit Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &expected);
    let restored = readback(&mut fixture, &send, &replies, 9, document);
    assert_eq!(restored.captions[0].colors, Some(changed_colors));
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(
        &mut fixture,
        &send,
        &replies,
        command(10, restored.document, Command::Undo {}),
    )
    .result
    .unwrap()
    else {
        panic!("one foreground edit Undo expected");
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let original_page = readback(&mut fixture, &send, &replies, 11, document);
    assert_eq!(original_page.captions[0].colors, Some(colors));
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
