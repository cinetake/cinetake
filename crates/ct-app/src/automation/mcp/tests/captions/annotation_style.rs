//! Existing annotation typography through authenticated MCP and ordinary frames.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationTextStyle, AnnotationVAlign, CaptionAlignment, DocumentRef, Edit, EditResult,
    Inspection,
};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{HAlign, Stroke, VAlign},
};

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: &DocumentRef, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = Some(document.clone());
    req.command = command;
    req
}
fn setting(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetAnnotationTextStyle {
            clip,
            font: "Arial".into(),
            size_millipixels: U64(36_000),
            color: [210, 32, 64, 255],
            bold: true,
            italic: true,
            align: CaptionAlignment::Right,
            valign: AnnotationVAlign::Bottom,
        }],
    }
}
fn edited(reply: &Reply, clip: U64, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("annotation style edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![EditResult::SetAnnotationTextStyle { clip }]
    );
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    changed: bool,
) -> Inspection {
    let model = f.app.root_project().clone();
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), state);
    let row = page
        .clips
        .iter()
        .find(|row| row.id == U64(f.clip.0))
        .unwrap();
    let Some(AnnotationTextStyle::Stored {
        font,
        font_truncated,
        size,
        color,
        bold,
        italic,
        align,
        valign,
    }) = row.annotation_style.as_ref()
    else {
        panic!("raw existing annotation style expected");
    };
    assert!(!font_truncated);
    assert_eq!(font, if changed { "Arial" } else { "Sans Serif" });
    assert_eq!(
        size.as_ref().unwrap().as_str(),
        if changed { "36" } else { "20" }
    );
    assert_eq!(
        *color,
        if changed {
            [210, 32, 64, 255]
        } else {
            [20, 30, 40, 255]
        }
    );
    assert_eq!((*bold, *italic), (changed, changed));
    assert_eq!(
        *align,
        if changed {
            CaptionAlignment::Right
        } else {
            CaptionAlignment::Left
        }
    );
    assert_eq!(
        *valign,
        if changed {
            AnnotationVAlign::Bottom
        } else {
            AnnotationVAlign::Top
        }
    );
    page
}
fn frame(project: &Project) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [320, 180], None).unwrap();
    assert_eq!(frame.len(), 320 * 180 * 4);
    frame
}

#[test]
fn actual_mcp_annotation_style_preserves_literal_geometry_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated existing typography", |project| {
            project.settings.canvas = [320, 180];
            project.settings.background = [16, 24, 40, 255];
            let mut annotation = Annotation::text("Stored words\nLiteral <x> Grüße");
            annotation.size = [288.0, 144.0];
            annotation.style.fill = Some([230, 230, 220, 255]);
            annotation.style.corner_radius = 7.0;
            annotation.style.stroke = Some(Stroke {
                color: [80, 100, 120, 255],
                width: 3.0,
                dashed: false,
            });
            let block = annotation.text.as_mut().unwrap();
            block.font = "Sans Serif".into();
            block.size = 20.0;
            block.padding = 12.0;
            block.line_height = 1.4;
            block.color = [20, 30, 40, 255];
            block.align = HAlign::Left;
            block.valign = VAlign::Top;
            block.outline = Some(Stroke {
                color: [255, 255, 255, 255],
                width: 0.5,
                dashed: false,
            });
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Retained annotation metadata".into());
            project
                .timeline
                .add_marker(Time::from_millis(200), "Retained marker");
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
    let before_frame = frame(&before);
    let before_history = history(&f);
    let clip = U64(id.0);
    let mut styled = before.clone();
    let ClipSource::Annotation(annotation) = &mut styled.timeline.tracks[0].clips[0].source else {
        panic!("existing shape text");
    };
    let block = annotation.text.as_mut().unwrap();
    block.font = "Arial".into();
    block.size = 36.0;
    block.color = [210, 32, 64, 255];
    block.bold = true;
    block.italic = true;
    block.align = HAlign::Right;
    block.valign = VAlign::Bottom;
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
    let mut sequence = 1;
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    assert_eq!(history(&f), before_history);
    let set = req(&mut sequence, &page.document, setting(clip));
    let reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&reply, clip, true);
    assert_eq!(
        f.app.root_project(),
        &styled,
        "only the seven requested existing text style fields may change"
    );
    let styled_frame = frame(f.app.root_project());
    assert_ne!(
        styled_frame, before_frame,
        "the existing text renderer visibly applies typography"
    );
    let styled_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, setting(clip));
    edited(&exchange(&mut f, &send, &replies, &noop), clip, false);
    assert_eq!(history(&f), styled_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, true);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("style Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(frame(f.app.root_project()), before_frame);
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    assert_eq!(page.document, document);
    let redo = req(&mut sequence, &page.document, Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(frame(f.app.root_project()), styled_frame);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("annotation-style.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &styled);
    assert_eq!(frame(reopened.root_project()), styled_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
