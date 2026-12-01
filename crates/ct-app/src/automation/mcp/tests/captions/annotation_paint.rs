//! Existing annotation fill/stroke through one actual authenticated MCP flow.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationPaint, AnnotationStroke, CaptionBackground, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{ShapeKind, Stroke},
};

const FILL: [u8; 4] = [220, 40, 60, 255];
const STROKE: [u8; 4] = [32, 64, 224, 255];
const ZERO: [u8; 4] = [17, 19, 23, 0];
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
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn edited(reply: &Reply, changed: bool, results: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("annotation paint edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, results);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    fill: CaptionBackground,
    stroke: bool,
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
    let Some(AnnotationPaint::Stored {
        fill: actual,
        stroke: actual_stroke,
    }) = row.annotation_paint.as_ref()
    else {
        panic!("saved shape paint expected");
    };
    assert_eq!(*actual, fill);
    if stroke {
        let AnnotationStroke::Stored {
            color,
            width,
            dashed,
        } = actual_stroke
        else {
            panic!("saved stroke expected");
        };
        assert_eq!(*color, STROKE);
        assert_eq!(width.as_ref().unwrap().as_str(), "4");
        assert!(!dashed);
    } else {
        assert_eq!(actual_stroke, &AnnotationStroke::None {});
    }
    page
}
fn expected(source: &Project, fill: Option<[u8; 4]>, stroke: bool) -> Project {
    let mut result = source.clone();
    let ClipSource::Annotation(annotation) = &mut result.timeline.tracks[0].clips[0].source else {
        panic!("shape annotation expected");
    };
    annotation.style.fill = fill;
    annotation.style.stroke = stroke.then_some(Stroke {
        color: STROKE,
        width: 4.0,
        dashed: false,
    });
    result
}
fn pixels(project: &Project, center: [u8; 4], edge: Option<[u8; 4]>) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Rectangle32x24 is centred at32,24. A centred4px stroke occupies x14..18
    // on the left, so pixel16 is fully inside it and far from the corners.
    for (x, expected) in [(32usize, Some(center)), (16, edge)] {
        if let Some(expected) = expected {
            let at = (24 * 64 + x) * 4;
            let actual = &frame[at..at + 4];
            assert!(
                actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
                "annotation paint ({x},24): {actual:?} versus {expected:?}"
            );
        }
    }
}

#[test]
fn actual_mcp_annotation_fill_stroke_none_alpha_zero_atomic_undo_retry_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated annotation paint", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = BACKGROUND;
            let mut annotation = Annotation::shape(ShapeKind::Rectangle, [40, 160, 80, 255]);
            annotation.size = [32.0, 24.0];
            annotation.style.corner_radius = 7.0;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Unchanged shape metadata".into());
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
    pixels(&before, [40, 160, 80, 255], None);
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
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        CaptionBackground::Rgba([40, 160, 80, 255]),
        false,
    );
    let none = req(
        &mut sequence,
        &page.document,
        batch(vec![Edit::SetAnnotationFill {
            clip,
            fill: CaptionBackground::None,
        }]),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &none),
        true,
        &[EditResult::SetAnnotationFill { clip }],
    );
    assert_eq!(f.app.root_project(), &expected(&before, None, false));
    pixels(f.app.root_project(), BACKGROUND, None);
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        CaptionBackground::None,
        false,
    );
    assert_eq!(page.document, document);
    let zero = req(
        &mut sequence,
        &page.document,
        batch(vec![Edit::SetAnnotationFill {
            clip,
            fill: CaptionBackground::Rgba(ZERO),
        }]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &zero),
        true,
        &[EditResult::SetAnnotationFill { clip }],
    );
    let transparent = expected(&before, Some(ZERO), false);
    assert_eq!(f.app.root_project(), &transparent);
    pixels(f.app.root_project(), BACKGROUND, None);
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        CaptionBackground::Rgba(ZERO),
        false,
    );
    let transparent_history = history(&f);
    let paint = batch(vec![
        Edit::SetAnnotationFill {
            clip,
            fill: CaptionBackground::Rgba(FILL),
        },
        Edit::SetAnnotationStroke {
            clip,
            color: STROKE,
            width_millipixels: U64(4000),
            dashed: false,
        },
    ]);
    let results = [
        EditResult::SetAnnotationFill { clip },
        EditResult::SetAnnotationStroke { clip },
    ];
    let set = req(&mut sequence, &page.document, paint.clone());
    let reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&reply, true, &results);
    let painted = expected(&before, Some(FILL), true);
    assert_eq!(f.app.root_project(), &painted);
    pixels(f.app.root_project(), FILL, Some(STROKE));
    let painted_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, paint);
    edited(&exchange(&mut f, &send, &replies, &noop), false, &results);
    assert_eq!(history(&f), painted_history);
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        CaptionBackground::Rgba(FILL),
        true,
    );
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one atomic paint Undo expected");
    };
    assert_eq!(f.app.root_project(), &transparent);
    assert_eq!(f.app.doc.editor.undo_id(), transparent_history.1);
    pixels(f.app.root_project(), BACKGROUND, None);
    let redo = req(&mut sequence, &document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("paint Redo expected");
    };
    assert_eq!(f.app.root_project(), &painted);
    let clear = req(
        &mut sequence,
        &document,
        batch(vec![Edit::ClearAnnotationStroke { clip }]),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear),
        true,
        &[EditResult::ClearAnnotationStroke { clip }],
    );
    assert_eq!(f.app.root_project(), &expected(&before, Some(FILL), false));
    pixels(f.app.root_project(), FILL, Some(FILL));
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        CaptionBackground::Rgba(FILL),
        false,
    );
    assert_eq!(page.document, document);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &painted);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("annotation-paint.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &painted);
    pixels(reopened.root_project(), FILL, Some(STROKE));
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
