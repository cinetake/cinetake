//! Explicit-track annotation creation, returned-ID editing and ordinary history.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationCreateKind, AnnotationCreateShape, CaptionBackground, Code, DocumentRef, Edit,
    EditResult, I64, Inspection,
};
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, Project, annotation::ShapeKind,
    project_theme::ProjectTheme,
};

const FILL: [u8; 4] = [220, 40, 60, 255];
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
fn create(track: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::AddAnnotation {
            track,
            start: I64(Time::from_millis(2000).0),
            duration: I64(Time::from_millis(1000).0),
            kind: AnnotationCreateKind::Shape {
                shape: AnnotationCreateShape::Rectangle,
            },
        }],
    }
}
fn configure(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![
            Edit::SetAnnotationFill {
                clip,
                fill: CaptionBackground::Rgba(FILL),
            },
            Edit::SetAnnotationSize {
                clip,
                width_millipixels: U64(32_000),
                height_millipixels: U64(24_000),
            },
        ],
    }
}
fn created(reply: &Reply) -> (DocumentRef, U64) {
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("annotation creation expected");
    };
    let [EditResult::AddAnnotation { clip }] = operations.as_slice() else {
        panic!("returned saved clip ID expected");
    };
    (document.clone(), *clip)
}
fn configured(reply: &Reply, clip: U64) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("returned-ID configuration expected");
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetAnnotationFill { clip },
            EditResult::SetAnnotationSize { clip }
        ]
    );
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let model = f.app.root_project().clone();
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), state);
    page
}
fn pixels(project: &Project, visible: bool) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(2500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    for ((x, y), expected) in [
        ((32usize, 24usize), if visible { FILL } else { BACKGROUND }),
        ((4, 4), BACKGROUND),
    ] {
        let at = (y * 64 + x) * 4;
        let actual = &frame[at..at + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "created annotation({x},{y}):{actual:?} versus{expected:?}"
        );
    }
    frame
}

#[test]
fn actual_mcp_annotation_create_explicit_track_returned_id_configure_retry_undo_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Generated free annotation destination", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = BACKGROUND;
            project.theme = Some(ProjectTheme::default());
            project.timeline.add_track(1);
            project
                .timeline
                .add_marker(Time::from_millis(200), "Retained marker");
            Ok(())
        })
        .unwrap();
    let track = U64(f.app.root_project().timeline.tracks[1].id.0);
    assert!(!f.app.root_project().timeline.tracks[1].magnetic);
    f.app.set_selection(vec![f.clip]);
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
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    let first = req(&mut sequence, &initial.document, create(track));
    let wire = serde_json::to_value(&first).unwrap();
    let fields = &wire["command"]["operations"][0];
    assert_eq!(
        fields["annotation"],
        json!({"kind":"shape","shape":"rectangle"})
    );
    assert!(fields.get("kind").is_none());
    let first_reply = exchange(&mut f, &send, &replies, &first);
    let (document, id) = created(&first_reply);
    let mut expected = before.clone();
    let mut annotation = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
    expected.theme_annotation(&mut annotation);
    let expected_id = expected
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::from_millis(2000),
                Time::from_millis(1000),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_eq!(id, U64(expected_id.0));
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only a normal themed annotation is inserted on the explicit saved track"
    );
    let create_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &first), first_reply);
    assert_eq!(history(&f), create_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    let row = page.clips.iter().find(|row| row.id == id).unwrap();
    assert_eq!(
        (row.track, row.start, row.duration),
        (
            track,
            I64(Time::from_millis(2000).0),
            I64(Time::from_millis(1000).0)
        )
    );
    assert_eq!(page.document, document);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one creation Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    assert_eq!(pixels(f.app.root_project(), false), before_frame);
    let again = req(&mut sequence, &document, create(track));
    let (document, id) = created(&exchange(&mut f, &send, &replies, &again));
    let recreated = f.app.root_project().clone();
    let recreated_history = history(&f);
    // Numeric identity may be reused by snapshot-based allocation; current DocRef
    // authority and exact retry receipts are the safety contract, not ID novelty.
    assert_eq!(exchange(&mut f, &send, &replies, &first), first_reply);
    assert_eq!(f.app.root_project(), &recreated);
    assert_eq!(history(&f), recreated_history);
    let stale = req(&mut sequence, &initial.document, configure(id));
    let refused = exchange(&mut f, &send, &replies, &stale);
    assert_eq!(refused.result.unwrap_err().code, Code::StaleDocument);
    assert_eq!(f.app.root_project(), &recreated);
    assert_eq!(history(&f), recreated_history);
    let config = req(&mut sequence, &document, configure(id));
    let document = configured(&exchange(&mut f, &send, &replies, &config), id);
    let mut painted = recreated.clone();
    let at = painted.timeline.find(ClipId(id.0)).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut painted.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!("returned annotation expected");
    };
    annotation.style.fill = Some(FILL);
    annotation.size = [32.0, 24.0];
    assert_eq!(f.app.root_project(), &painted);
    let painted_frame = pixels(f.app.root_project(), true);
    assert_ne!(painted_frame, before_frame);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(
        page.clips
            .iter()
            .any(|row| row.id == id && row.track == track)
    );
    assert_eq!(page.document, document);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("configuration has its own Undo");
    };
    assert_eq!(f.app.root_project(), &recreated);
    assert_eq!(f.app.doc.editor.undo_id(), recreated_history.1);
    let redo = req(&mut sequence, &document, Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &painted);
    assert_eq!(pixels(f.app.root_project(), true), painted_frame);
    assert_eq!(
        f.app.root_project().timeline.tracks[0],
        before.timeline.tracks[0]
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("created-annotation.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &painted);
    assert_eq!(pixels(reopened.root_project(), true), painted_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
