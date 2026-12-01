//! Existing held P4 work reaches real Ready; no speech model is invoked.
use super::*;
use crate::transcription_review::transcripts as stored;
use ct_model::transcript::*;

fn analyzed(app: &mut EditorApp, ctx: &Context) {
    let held = Arc::new(Held {
        status: Mutex::new(worker::Status::Preparing),
        finished: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        retired: AtomicBool::new(false),
    });
    let running = held.clone();
    assert!(start_with(app, ctx, move |_, _| Ok(Box::new(Fake(
        running
    )))));
    let request = app
        .transcription_review
        .active
        .as_ref()
        .unwrap()
        .stamp
        .request();
    let cues = cues();
    let path = &app.project().media[0].path;
    let pin = worker::source_identity::SourcePin::open(path, &AtomicBool::new(false)).unwrap();
    let analysis = TranscriptAnalysis {
        word_points: None,
        fingerprint: pin.fingerprint().clone(),
        provenance: TranscriptProvenance {
            language: "en".into(),
            engine_revision: "1".repeat(40),
            helper_build: "2".repeat(64),
            model_sha256: "3".repeat(64),
            vad_sha256: "4".repeat(64),
            decoder_policy: "synthetic-v1".into(),
            recognition_policy: "held-test-only".into(),
        },
        timing: TranscriptTiming {
            rate: 16000,
            precision: TranscriptTimingPrecision::Exact,
            source_origin: Time::ZERO,
            source_frames: 32000,
            retained_start: request.crop.start.to_samples(16000) as u64,
            retained_end: request.crop.end.to_samples(16000) as u64,
            requested_start: request.crop.start,
            requested_end: request.crop.end,
        },
        segments: cues
            .iter()
            .map(|cue| TranscriptSegmentData {
                start_sample: cue.start.to_samples(16000) as u64,
                end_sample: cue.end.to_samples(16000) as u64,
                original_text: cue.text.clone(),
                reviewed_text: cue.text.clone(),
            })
            .collect(),
    };
    *held.status.lock().unwrap() = worker::Status::Ready(Arc::new(worker::Report {
        cues,
        source: pin.snapshot().clone(),
        analysis: Some(analysis),
    }));
    held.finished.store(true, Ordering::SeqCst);
    update(app, ctx);
    assert_eq!(app.transcription_review.phase(), Phase::Ready);
}

#[test]
fn source_save_includes_unchecked_rows_consumes_once_and_undo_preserves_manual_captions() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = app.root_project().clone();
    analyzed(&mut app, &ctx);
    let draft = app.transcription_review.draft.as_mut().unwrap();
    draft.rows[0].included = false;
    draft.rows[0].cue.text = "Reviewed source text".into();
    draft.rows[1].included = false;
    assert!(!can_apply(&app));
    assert!(stored::can_save(&app));
    assert!(stored::save_reviewed(&mut app, &ctx));
    assert!(!stored::save_reviewed(&mut app, &ctx));
    assert!(!apply(&mut app, &ctx));
    let record = &app.root_project().transcripts.records()[0];
    assert_eq!(record.analysis.segments.len(), 2);
    assert_eq!(
        record.analysis.segments[0].original_text,
        "First generated cue"
    );
    assert_eq!(
        record.analysis.segments[0].reviewed_text,
        "Reviewed source text"
    );
    assert_eq!(
        app.root_project().timeline.captions,
        before.timeline.captions
    );
    let saved = app.root_project().to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&saved, None).unwrap(),
        *app.root_project()
    );
    assert!(app.doc.editor.undo());
    assert_eq!(*app.root_project(), before);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project().to_json(None).unwrap(), saved);
}

#[test]
fn source_replacement_is_explicit_and_stale_confirmation_cannot_replace() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    analyzed(&mut app, &ctx);
    assert!(stored::save_reviewed(&mut app, &ctx));
    let first = app.root_project().transcripts.clone();
    let clip = app.state.selection[0];
    app.edit("Trim selected occurrence", |project| {
        let at = project.timeline.find(clip).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.source_in = Time::from_millis(250);
        clip.duration = Time::from_millis(1000);
        Ok(())
    })
    .unwrap();
    analyzed(&mut app, &ctx);
    assert!(!stored::save_reviewed(&mut app, &ctx));
    assert_eq!(app.root_project().transcripts, first);
    app.transcription_review.draft.as_mut().unwrap().rows[0]
        .cue
        .text = "Changed after confirmation".into();
    assert!(!stored::confirm_save(&mut app, &ctx));
    assert_eq!(app.root_project().transcripts, first);
    assert!(!stored::save_reviewed(&mut app, &ctx));
    assert!(stored::confirm_save(&mut app, &ctx));
    let replacement = &app.root_project().transcripts.records()[0];
    assert_ne!(replacement.id, first.records()[0].id);
    assert_eq!(
        replacement.analysis.timing.coverage().unwrap(),
        Time::from_millis(250)..Time::from_millis(1250)
    );
    assert!(
        replacement
            .segment_ids
            .iter()
            .all(|id| !first.records()[0].segment_ids.contains(id))
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project().transcripts, first);
}
