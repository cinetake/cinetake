//! Hash-only generated transcript data; no inference, decoder or output device.
use super::*;
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project};
use std::sync::atomic::AtomicBool;

mod gui;

struct Fixture {
    _directory: tempfile::TempDir,
    path: std::path::PathBuf,
    first: SourceTranscript,
    second: SourceTranscript,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated-hash-only-input.bin");
        std::fs::write(
            &path,
            b"Generated source identity, never decoder or inference input",
        )
        .unwrap();
        let pin = verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
        let prototype = word_selection::tests::record();
        let mut analysis = prototype.analysis;
        analysis.word_points = None;
        analysis.fingerprint = pin.fingerprint().clone();
        analysis.segments[0].reviewed_text = "First reviewed segment".into();
        analysis.segments[1].reviewed_text = "Second reviewed segment".into();
        let first = SourceTranscript::new(
            prototype.id,
            MediaId(1),
            prototype.stream.clone(),
            analysis.clone(),
            prototype.segment_ids,
        )
        .unwrap();
        let second = SourceTranscript::new(
            TranscriptId::from_bytes([11; 16]).unwrap(),
            MediaId(2),
            prototype.stream,
            analysis,
            vec![
                TranscriptSegmentId::from_bytes([12; 16]).unwrap(),
                TranscriptSegmentId::from_bytes([13; 16]).unwrap(),
            ],
        )
        .unwrap();
        Self {
            _directory: directory,
            path,
            first,
            second,
        }
    }
    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        for (record, name) in [
            (&self.first, "First generated source"),
            (&self.second, "Other generated source"),
        ] {
            project.media.push(MediaItem {
                id: record.media,
                name: name.into(),
                path: self.path.clone(),
                cursor: None,
                info: MediaInfo {
                    duration: Time::from_millis(2000),
                    container: "generated-hash-only".into(),
                    video: vec![],
                    audio: vec![record.stream.clone()],
                    file_size: record.analysis.fingerprint.bytes,
                    is_still_image: false,
                },
                provenance: None,
            });
            project.transcripts.upsert(record.clone(), false).unwrap();
        }
        let selected = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Media {
                        media: self.first.media,
                        video_stream: None,
                        audio_stream: Some(self.first.stream.index),
                    },
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected]);
        open(&mut app);
        select_record(&mut app, self.first.id);
        app
    }
    fn unchanged(&self) {
        assert_eq!(
            std::fs::read(&self.path).unwrap(),
            b"Generated source identity, never decoder or inference input"
        );
    }
}
fn history(app: &EditorApp) -> (Project, u64, Option<u64>, Option<u64>, bool) {
    (
        app.root_project().clone(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn clean_navigation_noops_and_dirty_keep_discard_never_create_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let before = history(&app);
    assert!(!request_record(&mut app, fixture.first.id));
    assert!(!request_segment(&mut app, fixture.first.segment_ids[0]));
    assert!(!request_record(
        &mut app,
        TranscriptId::from_bytes([77; 16]).unwrap()
    ));
    assert!(!request_segment(
        &mut app,
        TranscriptSegmentId::from_bytes([78; 16]).unwrap()
    ));
    assert!(request_segment(&mut app, fixture.first.segment_ids[1]));
    assert!(!is_pending(&app));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Second reviewed segment"
    );
    assert!(request_record(&mut app, fixture.second.id));
    assert!(!is_pending(&app));
    assert!(request_record(&mut app, fixture.first.id));
    app.transcription_review.transcripts.text = "Unaccepted correction".into();
    assert!(request_segment(&mut app, fixture.first.segment_ids[1]));
    let first_request = pending(&app).unwrap();
    assert!(!request_record(&mut app, fixture.first.id));
    assert!(!request_segment(&mut app, fixture.first.segment_ids[0]));
    assert!(Arc::ptr_eq(&pending(&app).unwrap(), &first_request));
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.first.segment_ids[0])
    );
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Unaccepted correction"
    );
    assert!(!can_correct(&app));
    assert!(!can_verify(&app));
    cancel(&mut app);
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Unaccepted correction"
    );
    assert!(request_record(&mut app, fixture.second.id));
    let request = pending(&app).unwrap();
    assert!(discard(&mut app, &request));
    assert_eq!(
        app.transcription_review.transcripts.record,
        Some(fixture.second.id)
    );
    assert_eq!(
        app.transcription_review.transcripts.text,
        "First reviewed segment"
    );
    assert!(!is_pending(&app));
    app.transcription_review.transcripts.text = "Keep across Close".into();
    assert!(request_record(&mut app, fixture.first.id));
    close(&mut app);
    assert!(!is_pending(&app));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Keep across Close"
    );
    open(&mut app);
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Keep across Close"
    );
    assert_eq!(history(&app), before);
    fixture.unchanged();
}

#[test]
fn stale_discard_never_erases_new_text_owner_or_replacement_request() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    for reason in 0..4 {
        let mut app = fixture.app(&ctx);
        app.transcription_review.transcripts.text = "Unaccepted old draft".into();
        assert!(request_record(&mut app, fixture.second.id));
        let old = pending(&app).unwrap();
        match reason {
            0 => {
                app.transcription_review.transcripts.text = "Newer draft text".into();
            }
            1 => {
                app.doc.editor = app.doc.editor.clone();
                app.transcription_review.transcripts.text =
                    "Equal-numbered replacement owner draft".into();
            }
            2 => {
                app.edit_root("Target record changed", |project| {
                    let record = project.transcripts.get(&fixture.second.id).unwrap();
                    let revision = record.edit_revision;
                    project
                        .transcripts
                        .correct_text(
                            &fixture.second.id,
                            &fixture.second.segment_ids[0],
                            revision,
                            "Changed target".into(),
                        )
                        .map_err(|_| EditError::Nothing)
                })
                .unwrap();
            }
            _ => {
                cancel(&mut app);
                app.transcription_review.transcripts.text = "Replacement question draft".into();
                assert!(request_segment(&mut app, fixture.first.segment_ids[1]));
            }
        }
        let before = history(&app);
        let text = app.transcription_review.transcripts.text.clone();
        let segment = app.transcription_review.transcripts.segment;
        let replacement = pending(&app).unwrap();
        assert!(!discard(&mut app, &old));
        assert_eq!(history(&app), before);
        assert_eq!(app.transcription_review.transcripts.text, text);
        assert_eq!(app.transcription_review.transcripts.segment, segment);
        if reason == 3 {
            assert!(Arc::ptr_eq(&pending(&app).unwrap(), &replacement));
            assert!(discard(&mut app, &replacement));
            assert_eq!(
                app.transcription_review.transcripts.segment,
                Some(fixture.first.segment_ids[1])
            );
        } else {
            assert!(!is_pending(&app));
        }
        fixture.unchanged();
    }
}
