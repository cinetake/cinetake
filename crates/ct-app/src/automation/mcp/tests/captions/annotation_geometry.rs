//! Existing annotation size/radius through one actual authenticated MCP flow.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{AnnotationGeometry, DocumentRef, Edit, EditResult, Inspection};
use ct_model::{Annotation, ClipSource, Project, annotation::ShapeKind};

const FILL: [u8; 4] = [80, 180, 60, 255];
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
        operations: vec![
            Edit::SetAnnotationSize {
                clip,
                width_millipixels: U64(32_000),
                height_millipixels: U64(24_000),
            },
            Edit::SetAnnotationCornerRadius {
                clip,
                radius_millipixels: U64(8000),
            },
        ],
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
        panic!("annotation geometry edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![
            EditResult::SetAnnotationSize { clip },
            EditResult::SetAnnotationCornerRadius { clip }
        ]
    );
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    grown: bool,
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
    let Some(AnnotationGeometry::Stored {
        size,
        corner_radius,
    }) = row.annotation_geometry.as_ref()
    else {
        panic!("saved geometry expected");
    };
    assert_eq!(
        size.each_ref().map(|v| v.as_ref().unwrap().as_str()),
        if grown { ["32", "24"] } else { ["16", "12"] }
    );
    assert_eq!(
        corner_radius.as_ref().unwrap().as_str(),
        if grown { "8" } else { "2" }
    );
    page
}
fn pixels(project: &Project, grown: bool) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Small bounds24..40/18..30, large bounds16..48/12..36. New r8 excludes
    // pixel17,13 (it would lie inside the old r2 after size alone). No AA edges.
    for ((x, y), expected) in [
        ((32usize, 24usize), FILL),
        ((45, 24), if grown { FILL } else { BACKGROUND }),
        ((17, 13), BACKGROUND),
        ((4, 4), BACKGROUND),
    ] {
        let at = (y * 64 + x) * 4;
        let actual = &frame[at..at + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "annotation geometry ({x},{y}):{actual:?} versus{expected:?}"
        );
    }
    frame
}

#[test]
fn actual_mcp_annotation_size_radius_atomic_read_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated rounded rectangle geometry", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = BACKGROUND;
            let mut annotation = Annotation::shape(ShapeKind::RoundedRectangle, FILL);
            annotation.size = [16.0, 12.0];
            annotation.style.corner_radius = 2.0;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Retained annotation style and timing".into());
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
    let before_frame = pixels(&before, false);
    let before_history = history(&f);
    let clip = U64(id.0);
    let mut expected = before.clone();
    let ClipSource::Annotation(annotation) = &mut expected.timeline.tracks[0].clips[0].source
    else {
        panic!("existing annotation expected");
    };
    annotation.size = [32.0, 24.0];
    annotation.style.corner_radius = 8.0;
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
        &expected,
        "only annotation size and its radius change"
    );
    let grown_frame = pixels(f.app.root_project(), true);
    assert_ne!(grown_frame, before_frame);
    let grown_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, setting(clip));
    edited(&exchange(&mut f, &send, &replies, &noop), clip, false);
    assert_eq!(history(&f), grown_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, true);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one geometry batch Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    assert_eq!(pixels(f.app.root_project(), false), before_frame);
    let page = inspect(&mut f, &send, &replies, &mut sequence, false);
    assert_eq!(page.document, document);
    let redo = req(&mut sequence, &page.document, Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(pixels(f.app.root_project(), true), grown_frame);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("annotation-geometry.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(pixels(reopened.root_project(), true), grown_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
