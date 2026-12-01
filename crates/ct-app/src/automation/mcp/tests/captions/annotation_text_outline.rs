//! Existing text outline through authenticated MCP and the shared glyph renderer.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{HAlign, Stroke, VAlign},
};

const OUTLINE: [u8; 4] = [30, 210, 90, 255];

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
        operations: vec![Edit::SetAnnotationTextOutline {
            clip,
            color: OUTLINE,
            width_millipixels: U64(3000),
        }],
    }
}
fn clearing(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::ClearAnnotationTextOutline { clip }],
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
        panic!("annotation text-outline edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    present: bool,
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
    let outline = if present {
        json!({"color":OUTLINE,"width":"3","dashed":false})
    } else {
        Value::Null
    };
    assert_eq!(
        serde_json::to_value(row.annotation_text_outline.as_ref().unwrap()).unwrap(),
        json!({"state":"stored","outline":outline})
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
fn actual_mcp_annotation_text_outline_read_noop_retry_clear_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated existing outlined text target", |project| {
            project.settings.canvas = [320, 180];
            project.settings.background = [16, 24, 40, 255];
            let mut annotation = Annotation::text("Outline <x>\nGrüße Привет");
            annotation.size = [288.0, 144.0];
            annotation.style.fill = Some([40, 50, 60, 255]);
            annotation.style.stroke = Some(Stroke {
                color: [180, 190, 200, 255],
                width: 2.0,
                dashed: false,
            });
            let block = annotation.text.as_mut().unwrap();
            block.size = 36.0;
            block.padding = 10.0;
            block.color = [230, 220, 200, 255];
            block.align = HAlign::Left;
            block.valign = VAlign::Top;
            block.line_height = 1.2;
            block.outline = None;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Retained text, font, shape and paint".into());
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
    let clip = U64(id.0);
    let mut expected = before.clone();
    let ClipSource::Annotation(annotation) = &mut expected.timeline.tracks[0].clips[0].source
    else {
        panic!("existing shape text expected");
    };
    annotation.text.as_mut().unwrap().outline = Some(Stroke {
        color: OUTLINE,
        width: 3.0,
        dashed: false,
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
    let mut sequence = 1;
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    let set = req(&mut sequence, &page.document, setting(clip));
    let reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&reply, true, EditResult::SetAnnotationTextOutline { clip });
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only TextBlock.outline changes, not the shape stroke or literal text"
    );
    let outlined_frame = frame(f.app.root_project());
    assert_ne!(
        outlined_frame, before_frame,
        "the ordinary glyph-outline renderer visibly changes the picture"
    );
    assert_eq!(
        outlined_frame,
        frame(&expected),
        "ordinary independently authored model reference"
    );
    let outlined_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, setting(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetAnnotationTextOutline { clip },
    );
    assert_eq!(history(&f), outlined_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, true);
    let clear = req(&mut sequence, &page.document, clearing(clip));
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear),
        true,
        EditResult::ClearAnnotationTextOutline { clip },
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(frame(f.app.root_project()), before_frame);
    let clear_history = history(&f);
    let noop = req(&mut sequence, &document, clearing(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearAnnotationTextOutline { clip },
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one outline Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), outlined_history.1);
    assert_eq!(frame(f.app.root_project()), outlined_frame);
    let redo = req(&mut sequence, &document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("outline Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(frame(f.app.root_project()), before_frame);
    let undo = req(&mut sequence, &document, Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("annotation-text-outline.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(frame(reopened.root_project()), outlined_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
