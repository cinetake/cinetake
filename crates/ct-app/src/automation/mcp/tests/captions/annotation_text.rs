//! Literal existing annotation text through authenticated MCP, rendering and Undo.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipAnnotationText, DocumentRef, Edit, EditResult, Inspection};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{HAlign, Stroke, VAlign},
};

const LITERAL: &str = "Literal <b>& \"x\"\nGrüße • Привет • 日本語";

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
fn update(clip: U64, text: &str) -> Command {
    Command::EditBatch {
        operations: vec![Edit::UpdateAnnotationText {
            clip,
            text: text.into(),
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
        panic!("annotation text edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![EditResult::UpdateAnnotationText { clip }]);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    text: &str,
) -> Inspection {
    let model = f.app.root_project().clone();
    let old_history = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), old_history);
    let row = page
        .clips
        .iter()
        .find(|row| row.id == U64(f.clip.0))
        .unwrap();
    assert_eq!(
        row.annotation_text.as_ref(),
        Some(&ClipAnnotationText::Stored {
            text: text.into(),
            text_truncated: false
        })
    );
    page
}
fn expected(source: &Project, text: &str) -> Project {
    let mut result = source.clone();
    let ClipSource::Annotation(annotation) = &mut result.timeline.tracks[0].clips[0].source else {
        panic!("existing shape annotation expected");
    };
    annotation.text.as_mut().unwrap().text = text.into();
    result
}
fn frame(project: &Project) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [320, 180], None).unwrap();
    assert_eq!(frame.len(), 320 * 180 * 4);
    frame
}

#[test]
fn actual_mcp_existing_annotation_literal_unicode_multiline_empty_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated existing annotation text", |project| {
            project.settings.canvas = [320, 180];
            project.settings.background = [16, 24, 40, 255];
            let mut annotation = Annotation::text("Before");
            annotation.size = [288.0, 144.0];
            annotation.style.fill = Some([230, 230, 220, 255]);
            annotation.style.corner_radius = 7.0;
            annotation.style.stroke = Some(Stroke {
                color: [80, 100, 120, 255],
                width: 3.0,
                dashed: false,
            });
            let block = annotation.text.as_mut().unwrap();
            block.size = 20.0;
            block.padding = 10.0;
            block.color = [20, 30, 40, 255];
            block.align = HAlign::Left;
            block.valign = VAlign::Top;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Unchanged annotation metadata".into());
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
    let page = inspect(&mut f, &send, &replies, &mut sequence, "Before");
    assert_eq!(history(&f), before_history);
    let set = req(&mut sequence, &page.document, update(clip, LITERAL));
    let reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&reply, clip, true);
    let changed = expected(&before, LITERAL);
    assert_eq!(
        f.app.root_project(),
        &changed,
        "only existing block.text may change"
    );
    let changed_frame = frame(f.app.root_project());
    assert_ne!(
        changed_frame, before_frame,
        "literal text changes the normal rendered picture"
    );
    let changed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, update(clip, LITERAL));
    edited(&exchange(&mut f, &send, &replies, &noop), clip, false);
    assert_eq!(history(&f), changed_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, LITERAL);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("text Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(frame(f.app.root_project()), before_frame);
    let redo = req(&mut sequence, &document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("text Redo expected");
    };
    assert_eq!(f.app.root_project(), &changed);
    assert_eq!(frame(f.app.root_project()), changed_frame);
    let empty = req(&mut sequence, &document, update(clip, ""));
    edited(&exchange(&mut f, &send, &replies, &empty), clip, true);
    assert_eq!(f.app.root_project(), &expected(&before, ""));
    let page = inspect(&mut f, &send, &replies, &mut sequence, "");
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &changed);
    assert_eq!(frame(f.app.root_project()), changed_frame);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("literal-annotation.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &changed);
    assert_eq!(frame(reopened.root_project()), changed_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
