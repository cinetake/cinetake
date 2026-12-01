//! Existing spectrum/source controls through actual MCP and generated local audio.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    AnnotationAudioSource, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    Annotation, Clip, ClipSource, Project, Time,
    annotation::{AudioVisualizerSource, SpectrumBandCount},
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
fn configured(clip: U64, track: U64) -> Command {
    Command::EditBatch {
        operations: vec![
            Edit::SetAnnotationAudioSource {
                clip,
                source: AnnotationAudioSource::Track { track },
            },
            Edit::SetAnnotationSpectrumBands { clip, bands: 8 },
        ],
    }
}
fn edited(reply: &Reply, results: &[EditResult], changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("visualizer edit expected");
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
    source: &AnnotationAudioSource,
    bands: u8,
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
        serde_json::to_value(row.annotation_audio.as_ref().unwrap()).unwrap(),
        json!({"state":"stored","source":source,"bands":bands})
    );
    page
}
fn render(project: &Project) -> Vec<u8> {
    let frame = ct_engine::export::render_frame(project, Time::from_millis(1300), [288, 160], None)
        .unwrap();
    assert_eq!(frame.len(), 288 * 160 * 4);
    frame
}

#[test]
fn actual_mcp_annotation_audio_track_eight_bands_signal_unbound_undo_retry_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let tones = crate::spectrum_test_fixture::ToneFixture::new(2, false);
    let generated = tones.project();
    let id = f.clip;
    let source_path = generated.media[0].path.clone();
    let source_bytes = std::fs::read(&source_path).unwrap();
    f.app
        .edit("Generated spectrum with local tone track", |project| {
            project.settings.canvas = [288, 160];
            project.settings.background = [0, 0, 0, 255];
            project.media = generated.media.clone();
            let mut annotation = Annotation::audio_spectrum();
            annotation.size = [256.0, 120.0];
            annotation.style.fill = Some([30, 210, 90, 255]);
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Annotation(Box::new(annotation));
            clip.name = Some("Retained spectrum paint and geometry".into());
            project.timeline.add_track(1);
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
            project.timeline.tracks[1].locked = true;
            project
                .timeline
                .add_marker(Time::from_millis(200), "Retained marker");
            Ok(())
        })
        .unwrap();
    let target = f.app.root_project().timeline.tracks[1].id;
    let own = f.app.root_project().timeline.tracks[0].id;
    let clip = U64(id.0);
    let track = U64(target.0);
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let mut expected = before.clone();
    let ClipSource::Annotation(annotation) = &mut expected.timeline.tracks[0].clips[0].source
    else {
        panic!("existing spectrum expected");
    };
    annotation.audio_source = AudioVisualizerSource::TrackPreMaster(target);
    annotation.spectrum_bands = SpectrumBandCount::Eight;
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
        &AnnotationAudioSource::Composition {},
        32,
    );
    let set = req(&mut sequence, &page.document, configured(clip, track));
    let reply = exchange(&mut f, &send, &replies, &set);
    let results = [
        EditResult::SetAnnotationAudioSource { clip },
        EditResult::SetAnnotationSpectrumBands { clip },
    ];
    let document = edited(&reply, &results, true);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only saved local source and spectrum band count change"
    );
    let signal_frame = render(f.app.root_project());
    assert!(
        signal_frame
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[1] > 150 && p[0] < 100 && p[2] < 130),
        "the normal selected-track signal must produce visible green spectrum bars"
    );
    assert_eq!(signal_frame, render(&expected));
    // Independent source control: own visualizer-only track has no audio. Keeping
    // the same8band geometry but reading that track must not borrow Composition.
    let mut empty = expected.clone();
    let ClipSource::Annotation(annotation) = &mut empty.timeline.tracks[0].clips[0].source else {
        unreachable!();
    };
    annotation.audio_source = AudioVisualizerSource::TrackPreMaster(own);
    let empty_frame = render(&empty);
    assert!(
        empty_frame
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [0, 0, 0, 255])
    );
    assert_ne!(signal_frame, empty_frame);
    let signal_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set), reply);
    let noop = req(&mut sequence, &document, configured(clip, track));
    edited(&exchange(&mut f, &send, &replies, &noop), &results, false);
    assert_eq!(history(&f), signal_history);
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &AnnotationAudioSource::Track { track },
        8,
    );
    let undo = req(&mut sequence, &page.document, Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one source/bands Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &AnnotationAudioSource::Composition {},
        32,
    );
    assert_eq!(page.document, document);
    let redo = req(&mut sequence, &page.document, Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("source/bands Redo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    let unbind = req(
        &mut sequence,
        &document,
        Command::EditBatch {
            operations: vec![Edit::SetAnnotationAudioSource {
                clip,
                source: AnnotationAudioSource::Unbound {},
            }],
        },
    );
    edited(
        &exchange(&mut f, &send, &replies, &unbind),
        &[EditResult::SetAnnotationAudioSource { clip }],
        true,
    );
    let page = inspect(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &AnnotationAudioSource::Unbound {},
        8,
    );
    assert!(
        matches!(
            ct_engine::export::render_frame(
                f.app.root_project(),
                Time::from_millis(1300),
                [288, 160],
                None
            ),
            Err(ct_engine::export::ExportError::AudioSourceUnavailable)
        ),
        "Unbound is refused, never invented silence"
    );
    let undo = req(&mut sequence, &page.document, Command::Undo {});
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
    assert_eq!(std::fs::read(&source_path).unwrap(), source_bytes);
    assert_eq!(f.app.root_project().media[0].path, source_path);
    let saved = f.path("local-spectrum-source.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(render(reopened.root_project()), signal_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
    drop(tones);
}
