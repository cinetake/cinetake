//! Existing annotation shadow through the actual authenticated MCP service.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationShadow, AnnotationShadowValue, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{Shadow, ShapeKind},
};

const FILL: [u8; 4] = [80, 180, 60, 255];
const SHADOW: [u8; 4] = [32, 64, 224, 255];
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
fn set(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetAnnotationShadow {
            clip,
            color: SHADOW,
            distance_millipixels: crate::automation::protocol::I64(10000),
            blur_millipixels: U64(0),
        }],
    }
}
fn edited(reply: &Reply, operation: EditResult, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("annotation shadow edit expected")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![operation]);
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
    let row = page.clips.iter().find(|r| r.id == U64(f.clip.0)).unwrap();
    let Some(AnnotationShadow::Stored { shadow }) = row.annotation_shadow.as_ref() else {
        panic!("annotation shadow state")
    };
    if present {
        let AnnotationShadowValue::Stored {
            color,
            offset,
            blur,
        } = shadow
        else {
            panic!("saved shadow")
        };
        assert_eq!(*color, SHADOW);
        assert_eq!(offset[0].as_ref().unwrap().as_str(), "6.6000004");
        assert_eq!(offset[1].as_ref().unwrap().as_str(), "10");
        assert_eq!(blur.as_ref().unwrap().as_str(), "0");
    } else {
        assert_eq!(shadow, &AnnotationShadowValue::None {});
    }
    page
}
fn expected(before: &Project, present: bool) -> Project {
    let mut p = before.clone();
    let ClipSource::Annotation(a) = &mut p.timeline.tracks[0].clips[0].source else {
        panic!("annotation")
    };
    a.style.shadow = present.then_some(Shadow {
        color: SHADOW,
        offset: [10.0 * 0.66, 10.0],
        blur: 0.0,
    });
    p
}
fn pixels(project: &Project, present: bool) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Opaque rectangle x24..40,y18..30; translated shadow x30.6..46.6,y28..40.
    // Samples are several pixels from edges, independent of antialiasing.
    for (x, y, want) in [
        (32, 24, FILL),
        (44, 35, if present { SHADOW } else { BACKGROUND }),
        (35, 36, if present { SHADOW } else { BACKGROUND }),
        (44, 20, BACKGROUND),
        (4, 4, BACKGROUND),
    ] {
        let at = (y * 64 + x) * 4;
        let actual = &frame[at..at + 4];
        assert!(
            actual.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1),
            "shadow({x},{y}) {actual:?} vs {want:?}"
        );
    }
}
#[test]
fn actual_mcp_annotation_shadow_read_noop_retry_clear_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated annotation shadow", |p| {
            p.settings.canvas = [64, 48];
            p.settings.background = BACKGROUND;
            let mut a = Annotation::shape(ShapeKind::Rectangle, FILL);
            a.size = [16.0, 12.0];
            a.style.stroke = None;
            a.style.shadow = None;
            let c = &mut p.timeline.tracks[0].clips[0];
            assert_eq!(c.id, id);
            c.source = ClipSource::Annotation(Box::new(a));
            c.duration = Time::from_millis(1000);
            c.name = Some("Retained annotation".into());
            p.timeline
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
    let before_history = history(&f);
    pixels(&before, false);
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
                |r| client.exchange(r),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut seq = 1;
    let page = inspect(&mut f, &send, &replies, &mut seq, false);
    let clip = U64(id.0);
    let command = req(&mut seq, &page.document, set(clip));
    let reply = exchange(&mut f, &send, &replies, &command);
    let doc = edited(&reply, EditResult::SetAnnotationShadow { clip }, true);
    let changed = expected(&before, true);
    assert_eq!(f.app.root_project(), &changed);
    pixels(&changed, true);
    let saved_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &command), reply);
    assert_eq!(history(&f), saved_history);
    let noop = req(&mut seq, &doc, set(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        EditResult::SetAnnotationShadow { clip },
        false,
    );
    assert_eq!(history(&f), saved_history);
    let page = inspect(&mut f, &send, &replies, &mut seq, true);
    let undo = req(&mut seq, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    pixels(f.app.root_project(), false);
    let redo = req(&mut seq, &document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("Redo")
    };
    assert_eq!(f.app.root_project(), &changed);
    let clear = req(
        &mut seq,
        &document,
        Command::EditBatch {
            operations: vec![Edit::ClearAnnotationShadow { clip }],
        },
    );
    let doc = edited(
        &exchange(&mut f, &send, &replies, &clear),
        EditResult::ClearAnnotationShadow { clip },
        true,
    );
    assert_eq!(f.app.root_project(), &before);
    pixels(f.app.root_project(), false);
    let no_shadow_history = history(&f);
    let clear = req(
        &mut seq,
        &doc,
        Command::EditBatch {
            operations: vec![Edit::ClearAnnotationShadow { clip }],
        },
    );
    edited(
        &exchange(&mut f, &send, &replies, &clear),
        EditResult::ClearAnnotationShadow { clip },
        false,
    );
    assert_eq!(history(&f), no_shadow_history);
    let page = inspect(&mut f, &send, &replies, &mut seq, false);
    let undo = req(&mut seq, &page.document, Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &changed);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let path = f.path("annotation-shadow.ctproj");
    f.app.doc.save_as_new(&path).unwrap();
    let reopened = crate::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &changed);
    pixels(reopened.root_project(), true);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
