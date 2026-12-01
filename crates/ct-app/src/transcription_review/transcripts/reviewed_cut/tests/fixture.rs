use super::*;
use ct_model::transcript::*;
use ct_model::{ClipId, ClipSource, MediaId, MediaItem};

pub(super) struct Fixture {
    pub directory: tempfile::TempDir,
    pub path: PathBuf,
    pub original: Vec<u8>,
    pub record: SourceTranscript,
    info: ct_model::MediaInfo,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("owned-two-level-source.wav");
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
        for index in 0..32_000 {
            let sample = if index < 16_000 { 4096_i16 } else { 8192_i16 };
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();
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
                    rate: 16_000,
                    precision: TranscriptTimingPrecision::Exact,
                    source_origin: Time::ZERO,
                    source_frames: 32_000,
                    retained_start: 0,
                    retained_end: 32_000,
                    requested_start: Time::ZERO,
                    requested_end: ms(2_000),
                },
                segments: vec![
                    TranscriptSegmentData {
                        start_sample: 8_000,
                        end_sample: 16_000,
                        original_text: "Original first segment".into(),
                        reviewed_text: "Reviewed first segment".into(),
                    },
                    TranscriptSegmentData {
                        start_sample: 20_000,
                        end_sample: 24_000,
                        original_text: "Original second segment".into(),
                        reviewed_text: "Reviewed second segment".into(),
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
            path,
            original: bytes,
            record,
            info,
        }
    }

    pub fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: self.record.media,
            path: self.path.clone(),
            name: "Owned source".into(),
            info: self.info.clone(),
            cursor: None,
            provenance: None,
        });
        project
            .transcripts
            .upsert(self.record.clone(), false)
            .unwrap();
        let selected = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(3_000),
                    ms(2_000),
                    ClipSource::Media {
                        media: self.record.media,
                        video_stream: None,
                        audio_stream: Some(self.record.stream.index),
                    },
                    Time::ZERO,
                    Some(ms(2_000)),
                ),
            )
            .unwrap();
        project
            .timeline
            .captions
            .add(Time::ZERO, ms(500), "Before the cut".into());
        project
            .timeline
            .captions
            .add(ms(3_250), ms(4_750), "Manual caption".into());
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected]);
        self.authorize(&mut app);
        app
    }

    pub fn authorize(&self, app: &mut EditorApp) {
        super::super::super::open(app);
        super::super::super::select_record(app, self.record.id);
        let stamp = authority::Stamp::capture(app, self.record.id).unwrap();
        let pin = verification::SourcePin::open(&self.path, &AtomicBool::new(false)).unwrap();
        assert_eq!(pin.fingerprint(), &self.record.analysis.fingerprint);
        app.transcription_review.transcripts.verified = Some((stamp, Arc::new(pin)));
    }

    pub fn selected(app: &EditorApp) -> ClipId {
        app.state.selection[0]
    }
}

pub(super) fn reviewed(app: &mut EditorApp) {
    assert!(open(app));
    assert!(set_boundary(app, Boundary::Start, ms(3_500)));
    assert!(set_boundary(app, Boundary::End, ms(4_500)));
    assert!(confirm(app, true));
    assert!(panel_view(app).unwrap().can_apply);
}
