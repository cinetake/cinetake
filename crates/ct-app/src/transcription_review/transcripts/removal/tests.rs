use super::*;
use ct_model::transcript::*;
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project};
use std::sync::atomic::{AtomicBool, Ordering};

fn record(seed: u8, media: MediaId) -> SourceTranscript {
    SourceTranscript::new(
        TranscriptId::from_bytes([seed; 16]).unwrap(),
        media,
        ct_model::AudioStreamInfo {
            index: 0,
            sample_rate: 16_000,
            channels: 1,
            codec: "generated".into(),
            bit_rate: None,
            title: None,
        },
        TranscriptAnalysis {
            word_points: None,
            fingerprint: FileFingerprint {
                sha256: "a".repeat(64),
                bytes: 1,
            },
            provenance: TranscriptProvenance {
                language: "en".into(),
                engine_revision: "a".repeat(40),
                helper_build: "b".repeat(64),
                model_sha256: "c".repeat(64),
                vad_sha256: "d".repeat(64),
                decoder_policy: "generated".into(),
                recognition_policy: "generated".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::Exact,
                source_origin: Time::ZERO,
                source_frames: 32_000,
                retained_start: 0,
                retained_end: 32_000,
                requested_start: Time::ZERO,
                requested_end: Time::from_millis(2000),
            },
            segments: vec![TranscriptSegmentData {
                start_sample: 8000,
                end_sample: 16000,
                original_text: "Raw source segment".into(),
                reviewed_text: "Reviewed text".into(),
            }],
        },
        vec![TranscriptSegmentId::from_bytes([seed + 1; 16]).unwrap()],
    )
    .unwrap()
}

fn app(project: Project, selected: TranscriptId, ctx: &Context) -> EditorApp {
    let mut app = EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    super::super::open(&mut app);
    super::super::select_record(&mut app, selected);
    app
}

#[test]
fn orphan_cleanup_is_inert_until_confirm_and_one_undo_restores_exact_saved_metadata() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut first = record(1, MediaId(101));
    first.edit_revision = u64::MAX;
    let other = record(3, MediaId(102));
    let mut project = Project::default();
    project.transcripts.upsert(first.clone(), false).unwrap();
    project.transcripts.upsert(other.clone(), false).unwrap();
    project.timeline.captions = ct_model::captions::CaptionTrack::parse(
        "1\n00:00:00,000 --> 00:00:01,000\nManual caption remains\n",
        ct_model::captions::CaptionFormat::Srt,
    )
    .unwrap();
    // Root metadata cleanup does not require unlocking unrelated clip tracks.
    project.timeline.tracks[0].locked = true;
    let mut app = app(project, first.id, &ctx);
    app.state.playhead = Time::from_millis(700);
    app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let before = app.root_project().to_json(None).unwrap();
    let timeline = app.root_project().timeline.clone();
    let selection = app.state.selection.clone();
    let range = app.state.timeline.range;
    let undo = app.doc.editor.undo_id();
    assert!(app.root_project().media.is_empty());
    assert!(app.transcription_review.runtime.is_none());
    assert!(can_propose(&app));
    assert!(propose(&mut app));
    assert_eq!(pending(&app), Some(&first));
    assert_eq!(app.root_project().to_json(None).unwrap(), before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    cancel(&mut app);
    assert!(!confirm(&mut app));
    assert_eq!(app.root_project().to_json(None).unwrap(), before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(propose(&mut app));
    assert!(confirm(&mut app));
    assert_eq!(
        app.root_project().transcripts.records(),
        std::slice::from_ref(&other)
    );
    assert_eq!(app.transcription_review.transcripts.record, Some(other.id));
    assert_eq!(app.root_project().timeline, timeline);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.state.playhead, Time::from_millis(700));
    assert!(!confirm(&mut app));
    let removed = app.root_project().to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&removed, None)
            .unwrap()
            .transcripts
            .records(),
        &[other]
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project().to_json(None).unwrap(), before);
    assert_eq!(
        app.doc.editor.undo_id(),
        undo,
        "exactly one removal history entry"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project().to_json(None).unwrap(), removed);
    assert!(app.transcription_review.transcripts.verified.is_none());
    assert!(pending(&app).is_none());
}

#[test]
fn replacement_close_and_selection_transitions_make_confirmation_sticky_and_edit_refusal_is_inert()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let first = record(1, MediaId(101));
    let mut project = Project::default();
    project.transcripts.upsert(first.clone(), false).unwrap();
    project.timeline.tracks[0].magnetic = false;
    let clip = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([10, 20, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut app = app(project, first.id, &ctx);
    let unchanged = app.root_project().to_json(None).unwrap();
    let undo = app.doc.editor.undo_id();
    assert!(propose(&mut app));
    app.doc.editor = app.doc.editor.clone();
    assert!(
        !confirm(&mut app),
        "equal-numbered public editor replacement is another owner"
    );
    super::super::update(&mut app, &ctx);
    super::super::select_record(&mut app, first.id);
    assert!(propose(&mut app));
    app.set_selection(vec![clip]);
    app.set_selection(vec![]);
    assert!(
        !confirm(&mut app),
        "away and back before paint cannot revive a proposal"
    );
    assert!(propose(&mut app));
    super::super::close(&mut app);
    super::super::open(&mut app);
    assert!(!confirm(&mut app));
    assert_eq!(app.root_project().to_json(None).unwrap(), unchanged);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(propose(&mut app));
    app.edit_clip_live("Unfinished field", clip, |_| {});
    let opened = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.root_project().clone(),
    );
    assert!(!confirm(&mut app));
    assert!(
        app.has_open_live_edit(),
        "refusal must not finish another gesture"
    );
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.root_project().clone()
        ),
        opened
    );
    app.finish_live_edit();
}

struct Held {
    cancelled: AtomicBool,
    finished: AtomicBool,
    retired: AtomicBool,
}
struct Fake(Arc<Held>);
impl crate::transcription_review::Running for Fake {
    fn status(&self) -> worker::Status {
        worker::Status::Preparing
    }
    fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Release);
    }
    fn is_finished(&self) -> bool {
        self.0.finished.load(Ordering::Acquire)
    }
    fn retire(&mut self) {
        assert!(self.is_finished());
        self.0.retired.store(true, Ordering::Release);
    }
}
struct Release(Arc<AtomicBool>);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

#[test]
fn only_success_revokes_held_workers_and_preview_ownership_without_changing_displayed_range() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("owned-hash-only-source.bin");
    let bytes = b"generated identity fixture, never submitted to a decoder";
    std::fs::write(&path, bytes).unwrap();
    let pin = verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
    let mut first = record(1, MediaId(1));
    first.analysis.fingerprint = pin.fingerprint().clone();
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(1),
        name: "Generated hash fixture".into(),
        path: path.clone(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "fixture".into(),
            video: vec![],
            audio: vec![first.stream.clone()],
            file_size: bytes.len() as u64,
            is_still_image: false,
        },
        provenance: None,
    });
    project.transcripts.upsert(first.clone(), false).unwrap();
    let clip = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(3000),
                Time::from_millis(2000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = app(project, first.id, &ctx);
    app.set_selection(vec![clip]);
    let stamp = authority::Stamp::capture(&app, first.id).unwrap();
    let pin = Arc::new(pin);
    app.transcription_review.transcripts.verified = Some((stamp.clone(), Arc::clone(&pin)));
    let previous = Some((Time::from_millis(100), Time::from_millis(200)));
    app.state.timeline.range = previous;
    assert!(span_review::mark_start(&mut app));
    assert!(span_review::preview(&mut app));
    let displayed = app.state.timeline.range;
    assert_ne!(displayed, previous);
    let released = Arc::new(AtomicBool::new(false));
    let release = Release(Arc::clone(&released));
    app.transcription_review.transcripts.job = Some(
        verification::Job::start(stamp, &ctx, move |_, cancel| {
            while !released.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            assert!(cancel.load(Ordering::Acquire));
            Err("held verification was cancelled".into())
        })
        .unwrap(),
    );
    let held = Arc::new(Held {
        cancelled: AtomicBool::new(false),
        finished: AtomicBool::new(false),
        retired: AtomicBool::new(false),
    });
    // Deliberate ownership fixture: no model, decoder, recognition or device.
    app.transcription_review.worker = Some(Box::new(Fake(Arc::clone(&held))));
    let undo = app.doc.editor.undo_id();
    assert!(propose(&mut app));
    cancel(&mut app);
    assert!(!held.cancelled.load(Ordering::Acquire));
    assert!(
        !app.transcription_review
            .transcripts
            .job
            .as_ref()
            .unwrap()
            .is_cancelled()
    );
    assert!(Arc::ptr_eq(
        &app.transcription_review
            .transcripts
            .verified
            .as_ref()
            .unwrap()
            .1,
        &pin
    ));
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(propose(&mut app));
    let selection = app.state.selection.clone();
    let playhead = app.state.playhead;
    assert!(confirm(&mut app));
    assert!(app.root_project().transcripts.is_empty());
    assert_eq!(app.state.timeline.range, displayed);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, playhead);
    assert!(app.transcription_review.transcripts.verified.is_none());
    assert!(!span_review::can_clear_preview(&app));
    assert!(held.cancelled.load(Ordering::Acquire));
    assert!(!held.retired.load(Ordering::Acquire));
    assert!(app.transcription_review.worker.is_some());
    assert!(
        app.transcription_review
            .transcripts
            .job
            .as_ref()
            .unwrap()
            .is_cancelled()
    );
    assert!(app.transcription_review.transcripts.job.is_some());
    held.finished.store(true, Ordering::Release);
    drop(release);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while app.transcription_review.worker.is_some()
        || app.transcription_review.transcripts.job.is_some()
    {
        crate::transcription_review::update(&mut app, &ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(held.retired.load(Ordering::Acquire));
    assert_eq!(app.state.timeline.range, displayed);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(app.doc.editor.undo());
    crate::transcription_review::update(&mut app, &ctx);
    assert_eq!(app.root_project().transcripts.get(&first.id), Some(&first));
    assert!(app.transcription_review.transcripts.verified.is_none());
    assert!(pending(&app).is_none());
    assert!(!confirm(&mut app));
    assert_eq!(app.doc.editor.undo_id(), undo);
}
