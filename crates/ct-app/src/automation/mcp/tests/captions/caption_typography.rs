//! Existing caption size/margin through actual MCP, history and shared frame rendering.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn edits(id: U64, size: u64, margin: u64) -> Command {
    Command::EditBatch {
        operations: vec![
            Edit::SetCaptionSize {
                caption: id,
                size_millipixels: U64(size),
            },
            Edit::SetCaptionMargin {
                caption: id,
                margin_millipixels: U64(margin),
            },
        ],
    }
}
fn pixels(project: &ct_model::Project, changed: bool) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [128, 160], None).unwrap();
    // Literal one-line height: size+2*12 padding; lower edge=160-margin.
    // Before [102,150], after [58,130]. Probes avoid glyphs/rectangle edges;
    // text alpha0 leaves only an opaque blue background. Bound1 before execution.
    for (y, blue) in [
        (20usize, false),
        (64, changed),
        (116, true),
        (144, !changed),
    ] {
        let expected = if blue {
            [0, 128, 255, 255]
        } else {
            [0, 0, 0, 255]
        };
        let at = (y * 128 + 64) * 4;
        assert!(
            frame[at..at + 4]
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "caption typography y={y}: {:?} versus {expected:?}",
            &frame[at..at + 4]
        );
    }
}

#[test]
fn actual_mcp_caption_typography_read_batch_retry_noop_rollback_undo_reopen_and_frame() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [128, 160];
        p.settings.background = [0, 0, 0, 255];
        p.timeline.tracks[0].clips[0].source = ct_model::ClipSource::Color([0, 0, 0, 255]);
        let id = p
            .timeline
            .captions
            .add(Time::ZERO, Time::from_millis(2000), "X".into());
        let cue = p.timeline.captions.cue_mut(id).unwrap();
        cue.style.text.size = 24.0;
        cue.style.text.line_height = 1.0;
        cue.style.text.padding = 12.0;
        cue.style.text.color = [0; 4];
        cue.style.background = Some([0, 128, 255, 255]);
        cue.style.margin = 10.0;
        cue.identifier = Some("literal preserved identifier".into());
        cue.settings = "align:start".into();
    });
    let original = f.app.root_project().clone();
    let id = U64(original.timeline.captions.cues[0].id.0);
    let history = f.app.doc.editor.undo_id();
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    pixels(&original, false);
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
                |req| client.exchange(req),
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
    let bootstrap = next(
        &mut sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(&mut f, &send, &replies, &bootstrap)
        .result
        .unwrap()
    else {
        panic!("fresh document required")
    };
    let initial = page.document;
    let read = next(
        &mut sequence,
        Some(&initial),
        Command::InspectCaptions {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::CaptionInspection(page) = exchange(&mut f, &send, &replies, &read).result.unwrap()
    else {
        panic!("saved typography required")
    };
    let t = page.captions[0].typography.as_ref().unwrap();
    assert_eq!(t.size.as_ref().unwrap().as_str(), "24");
    assert_eq!(t.margin.as_ref().unwrap().as_str(), "10");
    let change = next(&mut sequence, Some(&initial), edits(id, 48_000, 30_000));
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one atomic typography change required")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetCaptionSize { caption: id },
            EditResult::SetCaptionMargin { caption: id }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected.timeline.captions.cues[0].style.text.size = 48.0;
    expected.timeline.captions.cues[0].style.margin = 30.0;
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let changed_history = f.app.doc.editor.undo_id();
    assert_ne!(history, changed_history);
    let noop = next(&mut sequence, Some(&document), edits(id, 48_000, 30_000));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(f.app.doc.editor.undo_id(), changed_history);
    let rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::SetCaptionSize {
                    caption: id,
                    size_millipixels: U64(72_000),
                },
                Edit::RemoveCaption {
                    caption: U64(u64::MAX),
                },
            ],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &rollback)
            .result
            .unwrap_err()
            .operation,
        Some(1)
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), changed_history);
    let read = next(
        &mut sequence,
        Some(&document),
        Command::InspectCaptions {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::CaptionInspection(page) = exchange(&mut f, &send, &replies, &read).result.unwrap()
    else {
        panic!("fresh typography required")
    };
    let t = page.captions[0].typography.as_ref().unwrap();
    assert_eq!(t.size.as_ref().unwrap().as_str(), "48");
    assert_eq!(t.margin.as_ref().unwrap().as_str(), "30");
    pixels(f.app.root_project(), true);
    let path = f.path("caption-typography.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo required")
    };
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(f.app.doc.editor.undo_id(), history);
    pixels(f.app.root_project(), false);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
}
