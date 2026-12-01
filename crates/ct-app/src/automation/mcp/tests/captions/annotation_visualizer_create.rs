//! Explicit-track visualizer creation through actual MCP and normal audio rendering.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationCreateKind, AnnotationCreateVisualizer, DocumentRef, Edit, EditResult, I64,
    Inspection,
};
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, Project,
    annotation::{AudioVisualizerSource, SpectrumBandCount},
    project_theme::ProjectTheme,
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
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let project = f.app.root_project().clone();
    let state = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), state);
    page
}
fn render(project: &Project) -> Vec<u8> {
    let frame = ct_engine::export::render_frame(project, Time::from_millis(1300), [704, 320], None)
        .unwrap();
    assert_eq!(frame.len(), 704 * 320 * 4);
    frame
}

#[test]
fn actual_mcp_visualizer_create_spectrum_default_signal_read_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let tones = crate::spectrum_test_fixture::ToneFixture::new(2, false);
    let generated = tones.project();
    let path = generated.media[0].path.clone();
    let source_bytes = std::fs::read(&path).unwrap();
    f.app
        .edit(
            "Generated audio and explicit visualizer destination",
            |project| {
                project.settings.canvas = [704, 320];
                project.media = generated.media.clone();
                let mut theme = ProjectTheme::default();
                theme.palette.fill = [30, 210, 90, 255];
                project.theme = Some(theme);
                project.timeline.add_track(1);
                project.timeline.add_track(2);
                let input = &generated.timeline.tracks[0].clips[0];
                project.timeline.insert_clip(
                    1,
                    Clip::new(
                        input.start,
                        input.duration,
                        input.source.clone(),
                        input.source_in,
                        input.source_len,
                    ),
                )?;
                project
                    .timeline
                    .add_marker(Time::from_millis(200), "Retained marker");
                Ok(())
            },
        )
        .unwrap();
    let track = U64(f.app.root_project().timeline.tracks[2].id.0);
    assert!(
        !f.app.root_project().timeline.tracks[2].locked
            && !f.app.root_project().timeline.tracks[2].magnetic
    );
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let baseline_frame = render(&before);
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
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    let create = req(
        &mut sequence,
        &page.document,
        Command::EditBatch {
            operations: vec![Edit::AddAnnotation {
                track,
                start: I64(0),
                duration: I64(Time::from_millis(2000).0),
                kind: AnnotationCreateKind::Visualizer {
                    visualizer: AnnotationCreateVisualizer::Spectrum,
                },
            }],
        },
    );
    let wire = serde_json::to_value(&create).unwrap();
    assert_eq!(
        wire["command"]["operations"][0]["annotation"],
        json!({"kind":"visualizer","visualizer":"spectrum"})
    );
    let reply = exchange(&mut f, &send, &replies, &create);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual visualizer creation expected");
    };
    let document = document.clone();
    let [EditResult::AddAnnotation { clip }] = operations.as_slice() else {
        panic!("new visualizer identity expected");
    };
    let id = *clip;
    let mut expected = before.clone();
    let mut annotation = Annotation::audio_spectrum();
    expected.theme_annotation(&mut annotation);
    let expected_id = expected
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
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
        "normal defaults and theme, no placement or source-control magic"
    );
    let ClipSource::Annotation(annotation) = &f
        .app
        .root_project()
        .timeline
        .clip(ClipId(id.0))
        .unwrap()
        .source
    else {
        panic!("saved spectrum annotation expected");
    };
    assert_eq!(annotation.audio_source, AudioVisualizerSource::Composition);
    assert_eq!(annotation.spectrum_bands, SpectrumBandCount::ThirtyTwo);
    assert_eq!(annotation.size, [640.0, 240.0]);
    let created_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &create), reply);
    assert_eq!(history(&f), created_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    let row = page.clips.iter().find(|row| row.id == id).unwrap();
    assert_eq!(
        (row.track, row.start, row.duration),
        (track, I64(0), I64(Time::from_millis(2000).0))
    );
    assert_eq!(page.document, document);
    let signal_frame = render(f.app.root_project());
    assert_ne!(signal_frame, baseline_frame);
    assert!(
        signal_frame
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[1] > 150 && p[0] < 100 && p[2] < 130),
        "the newly created spectrum must draw the generated composition signal"
    );
    assert_eq!(signal_frame, render(&expected));
    let mut silent = expected.clone();
    silent.timeline.tracks[1].muted = true;
    assert_eq!(
        render(&silent),
        baseline_frame,
        "same default visualizer with no audible source draws no invented signal"
    );
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one visualizer creation Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    assert_eq!(render(f.app.root_project()), baseline_frame);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(!page.clips.iter().any(|row| row.id == id));
    assert_eq!(page.document, document);
    let redo = req(&mut sequence, &page.document, Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(render(f.app.root_project()), signal_frame);
    assert_eq!(
        f.app.root_project().timeline.tracks[..2],
        before.timeline.tracks[..2]
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&path).unwrap(), source_bytes);
    let saved = f.path("created-spectrum.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(render(reopened.root_project()), signal_frame);
    assert_eq!(std::fs::read(&path).unwrap(), source_bytes);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
    drop(tones);
}
