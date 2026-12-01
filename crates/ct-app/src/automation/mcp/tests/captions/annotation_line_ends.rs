//! Existing straight-line heads through the actual authenticated MCP/frame path.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationLineEnd, AnnotationLineEnds, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    Annotation, ClipSource, Project,
    annotation::{AnnotationKind, LineEnd},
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
        operations: vec![Edit::SetAnnotationLineEnds {
            clip,
            start: AnnotationLineEnd::Arrow,
            end: AnnotationLineEnd::Dot,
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
        panic!("line-end edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![EditResult::SetAnnotationLineEnds { clip }]
    );
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    heads: bool,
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
    assert_eq!(
        row.annotation_line_ends.as_ref(),
        Some(&AnnotationLineEnds::Stored {
            start: if heads {
                AnnotationLineEnd::Arrow
            } else {
                AnnotationLineEnd::None
            },
            end: if heads {
                AnnotationLineEnd::Dot
            } else {
                AnnotationLineEnd::None
            },
            freehand: false
        })
    );
    page
}
fn pixels(project: &Project, heads: bool) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [96, 64], None).unwrap();
    assert_eq!(frame.len(), 96 * 64 * 4);
    // Line bounds16..80/20..44, shaft y32/width4; arrow triangle vertices
    // (16,32)/(28,25)/(28,39), dot centre(74.4,32)/r5.6. Interior-only probes.
    for ((x, y), expected) in [
        ((25usize, 28usize), if heads { COLOR } else { BACKGROUND }),
        ((74, 28), if heads { COLOR } else { BACKGROUND }),
        ((48, 32), COLOR),
        ((4, 4), BACKGROUND),
    ] {
        let at = (y * 96 + x) * 4;
        let actual = &frame[at..at + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "line head ({x},{y}):{actual:?} versus{expected:?}"
        );
    }
    frame
}

#[test]
fn actual_mcp_line_arrow_dot_read_noop_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated existing straight line", |project| {
            project.settings.canvas = [96, 64];
            project.settings.background = BACKGROUND;
            let mut annotation = Annotation::arrow(COLOR);
            annotation.kind = AnnotationKind::Line {
                start: LineEnd::None,
                end: LineEnd::None,
            };
            annotation.size = [64.0, 24.0];
            annotation.style.stroke.as_mut().unwrap().width = 4.0;
            assert!(annotation.freehand.is_none() && annotation.sketch.is_none());
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Retained line metadata".into());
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
        panic!("existing line expected");
    };
    annotation.kind = AnnotationKind::Line {
        start: LineEnd::Arrow,
        end: LineEnd::Dot,
    };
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
    let wire = serde_json::to_value(&set).unwrap();
    let fields = &wire["command"]["operations"][0];
    assert_eq!(fields["start_end"], "arrow");
    assert_eq!(fields["end_end"], "dot");
    assert!(fields.get("start").is_none() && fields.get("end").is_none());
    let reply = exchange(&mut f, &send, &replies, &set);
    let document = edited(&reply, clip, true);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only the two existing line-end enums may change"
    );
    let headed_frame = pixels(f.app.root_project(), true);
    assert_ne!(headed_frame, before_frame);
    let headed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, setting(clip));
    edited(&exchange(&mut f, &send, &replies, &noop), clip, false);
    assert_eq!(history(&f), headed_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence, true);
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one line-end Undo expected");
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
    assert_eq!(pixels(f.app.root_project(), true), headed_frame);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("annotation-line-ends.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(pixels(reopened.root_project(), true), headed_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
