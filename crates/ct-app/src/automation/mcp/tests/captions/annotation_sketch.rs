//! Canonical sketch duration through authenticated MCP and normal frame sampling.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64, Inspection};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{AnnotationKind, LineEnd},
    sketch::Sketch,
};

const COLOR: [u8; 4] = [220, 80, 40, 255];
const BACKGROUND: [u8; 4] = [16, 24, 40, 255];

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
        operations: vec![Edit::SetAnnotationSketch {
            clip,
            duration: I64(Time::from_millis(1000).0),
        }],
    }
}
fn clearing(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::ClearAnnotationSketch { clip }],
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
        panic!("annotation sketch edit expected");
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
    animated: bool,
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
    let curve = if animated {
        json!({"state":"canonical","duration":"705600000"})
    } else {
        Value::Null
    };
    assert_eq!(
        serde_json::to_value(row.annotation_sketch.as_ref().unwrap()).unwrap(),
        json!({"state":"stored","sketch":curve})
    );
    page
}
fn pixels(project: &Project, animated: bool) -> Vec<Vec<u8>> {
    // A straight path without heads is100px long and starts at x14. Canonical1s
    // progress is empty at0, reaches x64 at500ms and is complete at1000ms.
    [0, 500, 1000]
        .into_iter()
        .map(|millis| {
            let frame = ct_engine::export::render_frame(
                project,
                Time::from_millis(millis),
                [128, 64],
                None,
            )
            .unwrap();
            assert_eq!(frame.len(), 128 * 64 * 4);
            for (x, drawn) in [
                (32usize, !animated || millis >= 500),
                (96, !animated || millis >= 1000),
            ] {
                let expected = if drawn { COLOR } else { BACKGROUND };
                let at = (32 * 128 + x) * 4;
                let actual = &frame[at..at + 4];
                assert!(
                    actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
                    "sketch {millis}ms({x},32):{actual:?} versus{expected:?}"
                );
            }
            frame
        })
        .collect()
}

#[test]
fn actual_mcp_annotation_sketch_canonical_read_samples_noop_retry_clear_undo_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated existing line with explicit stroke", |project| {
            project.settings.canvas = [128, 64];
            project.settings.background = BACKGROUND;
            let mut annotation = Annotation::arrow(COLOR);
            annotation.kind = AnnotationKind::Line {
                start: LineEnd::None,
                end: LineEnd::None,
            };
            annotation.size = [100.0, 20.0];
            annotation.style.fill = None;
            annotation.style.stroke.as_mut().unwrap().width = 4.0;
            assert!(annotation.freehand.is_none() && annotation.sketch.is_none());
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.name = Some("Retained line and paint".into());
            project
                .timeline
                .add_marker(Time::from_millis(200), "Retained marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let full_frames = pixels(&before, false);
    let clip = U64(id.0);
    let mut expected = before.clone();
    let ClipSource::Annotation(annotation) = &mut expected.timeline.tracks[0].clips[0].source
    else {
        panic!("existing line expected");
    };
    annotation.sketch = Some(Sketch::new(Time::from_millis(1000)));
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
    let document = edited(&reply, true, EditResult::SetAnnotationSketch { clip });
    assert_eq!(
        f.app.root_project(),
        &expected,
        "Set changes only the existing sketch slot, not paint/geometry/clocks"
    );
    let animated_frames = pixels(f.app.root_project(), true);
    assert_ne!(animated_frames[0], full_frames[0]);
    let animated_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, setting(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetAnnotationSketch { clip },
    );
    assert_eq!(history(&f), animated_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, true);
    let clear = req(&mut sequence, &page.document, clearing(clip));
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear),
        true,
        EditResult::ClearAnnotationSketch { clip },
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(pixels(f.app.root_project(), false), full_frames);
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    assert_eq!(page.document, document);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), animated_history.1);
    assert_eq!(pixels(f.app.root_project(), true), animated_frames);
    let redo = req(&mut sequence, &document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(pixels(f.app.root_project(), false), full_frames);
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
    let saved = f.path("annotation-sketch.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(pixels(reopened.root_project(), true), animated_frames);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
