use super::*;
use ct_model::transcript::*;
use ct_model::{ClipSource, MediaId, MediaItem, Project};

struct Fixture {
    directory: tempfile::TempDir,
    record: SourceTranscript,
    path: std::path::PathBuf,
    info: ct_model::MediaInfo,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("constant-mono.wav");
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&64_036_u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&16_000_u32.to_le_bytes());
        bytes.extend_from_slice(&32_000_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&64_000_u32.to_le_bytes());
        for _ in 0..32_000 {
            bytes.extend_from_slice(&4096_i16.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        let info = ct_media::probe(&path).unwrap();
        let pin = verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
        let record = SourceTranscript::new(
            TranscriptId::from_bytes([1; 16]).unwrap(),
            MediaId(1),
            info.audio[0].clone(),
            TranscriptAnalysis {
                word_points: None,
                fingerprint: pin.fingerprint().clone(),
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
                    rate: 16000,
                    precision: TranscriptTimingPrecision::Exact,
                    source_origin: Time::ZERO,
                    source_frames: 32000,
                    retained_start: 0,
                    retained_end: 32000,
                    requested_start: Time::ZERO,
                    requested_end: Time::from_millis(2000),
                },
                segments: vec![
                    TranscriptSegmentData {
                        start_sample: 8000,
                        end_sample: 16000,
                        original_text: "first".into(),
                        reviewed_text: "first".into(),
                    },
                    TranscriptSegmentData {
                        start_sample: 20000,
                        end_sample: 24000,
                        original_text: "last".into(),
                        reviewed_text: "last".into(),
                    },
                ],
            },
            vec![
                TranscriptSegmentId::from_bytes([2; 16]).unwrap(),
                TranscriptSegmentId::from_bytes([3; 16]).unwrap(),
            ],
        )
        .unwrap();
        Self {
            directory,
            record,
            path,
            info,
        }
    }
    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "literal source".into(),
            path: self.path.clone(),
            cursor: None,
            info: self.info.clone(),
            provenance: None,
        });
        project
            .transcripts
            .upsert(self.record.clone(), false)
            .unwrap();
        let mut selected = None;
        for track in 0..2 {
            project.timeline.tracks[track].magnetic = false;
            let id = project
                .timeline
                .insert_clip(
                    track,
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
            selected.get_or_insert(id);
        }
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected.unwrap()]);
        super::super::open(&mut app);
        super::super::select_record(&mut app, self.record.id);
        self.authorize(&mut app);
        assert!(mark_start(&mut app));
        super::super::select_segment(&mut app, self.record.segment_ids[1]);
        assert!(mark_end(&mut app));
        app
    }
    fn authorize(&self, app: &mut EditorApp) {
        let stamp = authority::Stamp::capture(app, self.record.id).unwrap();
        let pin = verification::SourcePin::open(&self.path, &AtomicBool::new(false)).unwrap();
        app.transcription_review.transcripts.verified = Some((stamp, Arc::new(pin)));
    }
}
fn retire(app: &mut EditorApp, ctx: &Context) {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while app.transcription_review.transcripts.span.render.is_some() {
        super::super::update(app, ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
}

#[test]
fn range_preview_restores_only_its_unmodified_range_and_strong_owner_without_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let project = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let before = Some((Time::from_millis(100), Time::from_millis(200)));
    app.state.timeline.range = before;
    let proposed = summary(&app).unwrap();
    assert_eq!(
        proposed.timeline,
        Time::from_millis(3500)..Time::from_millis(4500)
    );
    assert!(proposed.spans_gaps);
    assert!(preview(&mut app));
    clear_preview(&mut app);
    assert_eq!(app.state.timeline.range, before);
    assert!(preview(&mut app));
    let foreign = Some((Time::from_millis(500), Time::from_millis(750)));
    app.state.timeline.range = foreign;
    clear_preview(&mut app);
    assert_eq!(app.state.timeline.range, foreign);
    assert!(preview(&mut app));
    let displayed = app.state.timeline.range;
    app.doc.editor = app.doc.editor.clone();
    super::super::update(&mut app, &ctx);
    assert_eq!(
        app.state.timeline.range, displayed,
        "new equal-numbered owner is untouched"
    );
    assert!(summary(&app).is_none());
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.root_project(), &project);
}

#[test]
fn root_mix_manual_output_plays_both_tracks_and_drains_without_model_or_history_changes() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let project = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let playhead = app.state.playhead;
    assert!(app.transcription_review.runtime.is_none());
    assert!(
        !can_audition(&app),
        "headless app must never discover an output device"
    );
    assert!(!audition(&mut app, &ctx));
    let (output, sink, mut device) = ct_audio::manual_output(16000);
    assert!(set_audition_output(&mut app, output, sink));
    assert_eq!(
        window(&app).unwrap(),
        Time::from_millis(3250)..Time::from_millis(4750)
    );
    assert!(audition(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert_eq!(status(&app), Phase::Playing);
    let mut heard = Vec::new();
    for _ in 0..100 {
        let ready = device.ready_frames();
        if ready > 0 {
            let mut samples = vec![0.0; ready * 2];
            device.pull(&mut samples);
            heard.extend(samples);
        }
        super::super::update(&mut app, &ctx);
        if status(&app) == Phase::Finished {
            break;
        }
    }
    assert_eq!(heard.len(), 48_000);
    assert!(
        heard.iter().all(|sample| *sample == 0.25),
        "root mix includes the unselected second track"
    );
    assert_eq!(status(&app), Phase::Finished);
    assert!(!can_stop(&app));
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.root_project(), &project);
    drop(app);
    drop(device);
    fixture.directory.close().unwrap();
}

#[test]
fn close_cancels_owned_render_keeps_retirement_and_rejects_a_changed_mix_dependency() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let (output, sink, mut device) = ct_audio::manual_output(16000);
    assert!(set_audition_output(&mut app, output, sink));
    assert!(audition(&mut app, &ctx));
    super::super::close(&mut app);
    assert!(
        app.transcription_review.transcripts.span.render.is_some(),
        "cancel does not detach a render owner"
    );
    assert_eq!(status(&app), Phase::Cancelling);
    assert!(!can_audition(&app));
    let mut silent = [1.0; 64];
    device.pull(&mut silent);
    assert_eq!(silent, [0.0; 64]);
    retire(&mut app, &ctx);
    assert!(app.transcription_review.transcripts.span.active.is_none());
    assert!(app.transcription_review.transcripts.span.output.is_none());

    let extra = fixture.directory.path().join("unrelated-owned-resource");
    std::fs::write(&extra, b"old bytes").unwrap();
    app.edit("Add declared dependency", |project| {
        let mut item = project.media[0].clone();
        item.id = MediaId(2);
        item.path = extra.clone();
        project.media.push(item);
        Ok(())
    })
    .unwrap();
    super::super::open(&mut app);
    fixture.authorize(&mut app);
    assert!(mark_start(&mut app));
    assert!(mark_end(&mut app));
    let (output, sink, mut device) = ct_audio::manual_output(16000);
    assert!(set_audition_output(&mut app, output, sink));
    assert!(audition(&mut app, &ctx));
    // No polling/adoption occurs between worker completion and this mutation.
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !app
        .transcription_review
        .transcripts
        .span
        .render
        .as_ref()
        .unwrap()
        .is_finished()
    {
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    std::fs::write(&extra, b"changed bytes and length").unwrap();
    super::super::update(&mut app, &ctx);
    assert_eq!(status(&app), Phase::Stale);
    assert!(app.transcription_review.transcripts.span.render.is_none());
    assert!(app.transcription_review.transcripts.span.output.is_none());
    device.pull(&mut silent);
    assert_eq!(silent, [0.0; 64]);
}
