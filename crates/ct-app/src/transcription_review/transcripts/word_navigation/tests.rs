use super::*;
use crate::transcription_review::commands::Command;
use ct_model::transcript::*;
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project, Speed};
use std::sync::atomic::AtomicBool;

mod filler_review;

struct Fixture {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    record: SourceTranscript,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("generated-word-hash-input.bin");
        std::fs::write(
            &path,
            b"owned generated hash input; never decoded or played",
        )
        .unwrap();
        let pin = verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
        let record = SourceTranscript::new_with_word_ids(
            TranscriptId::from_bytes([1; 16]).unwrap(),
            MediaId(1),
            ct_model::media::AudioStreamInfo {
                index: 7,
                sample_rate: 16000,
                channels: 1,
                codec: "synthetic".into(),
                bit_rate: None,
                title: None,
            },
            TranscriptAnalysis {
                fingerprint: pin.fingerprint().clone(),
                provenance: TranscriptProvenance {
                    language: "en".into(),
                    engine_revision: "a".repeat(40),
                    helper_build: "b".repeat(64),
                    model_sha256: "c".repeat(64),
                    vad_sha256: "d".repeat(64),
                    decoder_policy: "synthetic".into(),
                    recognition_policy: "synthetic-word-points".into(),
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
                        start_sample: 0,
                        end_sample: 25600,
                        original_text: "red green blue".into(),
                        reviewed_text: "Corrected spelling remains separate".into(),
                    },
                    TranscriptSegmentData {
                        start_sample: 25600,
                        end_sample: 30400,
                        original_text: "later".into(),
                        reviewed_text: "Later reviewed segment".into(),
                    },
                ],
                word_points: Some(TranscriptWordPoints {
                    method: TranscriptWordPointMethod::DtwFirstLexicalTokenV1,
                    anchors: [(0, 3, 50), (4, 9, 100), (10, 14, 150)]
                        .into_iter()
                        .enumerate()
                        .map(|(index, (byte_start, byte_end, native_point_cs))| {
                            TranscriptWordPointData {
                                segment_index: 0,
                                byte_start,
                                byte_end,
                                island_start_sample: 0,
                                island_end_sample: 32000,
                                native_point_cs,
                                token_id: index as u32,
                            }
                        })
                        .collect(),
                }),
            },
            vec![
                TranscriptSegmentId::from_bytes([2; 16]).unwrap(),
                TranscriptSegmentId::from_bytes([3; 16]).unwrap(),
            ],
            vec![
                TranscriptWordId::from_bytes([4; 16]).unwrap(),
                TranscriptWordId::from_bytes([5; 16]).unwrap(),
                TranscriptWordId::from_bytes([6; 16]).unwrap(),
            ],
        )
        .unwrap();
        Self {
            _dir: dir,
            path,
            record,
        }
    }

    fn app(&self, ctx: &Context) -> EditorApp {
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: self.record.media,
            name: "Generated word-position source".into(),
            path: self.path.clone(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(2000),
                container: "fixture".into(),
                video: vec![],
                audio: vec![self.record.stream.clone()],
                file_size: self.record.analysis.fingerprint.bytes,
                is_still_image: false,
            },
            provenance: None,
        });
        project
            .transcripts
            .upsert(self.record.clone(), false)
            .unwrap();
        let mut clip = Clip::new(
            Time::from_millis(3000),
            Time::from_millis(500),
            ClipSource::Media {
                media: self.record.media,
                video_stream: None,
                audio_stream: Some(7),
            },
            Time::from_millis(750),
            Some(Time::from_millis(2000)),
        );
        clip.speed = Speed::from_ppm(1_500_000);
        let id = project.timeline.insert_clip(0, clip).unwrap();
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![id]);
        open(&mut app);
        select_record(&mut app, self.record.id);
        app
    }
}

#[test]
fn original_word_widgets_seek_only_the_verified_visible_occurrence_without_editing() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    let fixture = Fixture::new();
    let [red, green, blue] = fixture.record.word_ids[..] else {
        unreachable!()
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1600.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| fixture.app(ui.ctx()));
                update(app, ui.ctx());
                panel::contents(ui, app);
            },
            None,
        );
    h.run_steps(3);
    h.get_by_label(&ct_i18n::tr("transcript-word-warning"));
    h.get_by_role_and_label(Role::Button, "green");
    assert!(!can_seek(h.state().as_ref().unwrap(), green));
    assert!(!Command::SeekWord.enabled(h.state().as_ref().unwrap()));
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-verify"))
        .click();
    h.run_steps(2);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while h
        .state()
        .as_ref()
        .unwrap()
        .transcription_review
        .transcripts
        .job
        .is_some()
    {
        h.run_steps(1);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    let app = h.state().as_ref().unwrap();
    assert!(app.transcription_review.runtime.is_none());
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let selection = app.state.selection.clone();
    assert!(!can_seek(app, red));
    assert!(can_seek(app, green));
    assert!(!can_seek(app, blue)); // Exact half-open trim end; no boundary snapping.
    h.get_by_role_and_label(Role::Button, "green").click();
    h.run_steps(2);
    let app = h.state().as_ref().unwrap();
    assert_eq!(
        app.state.playhead,
        Time(Time::from_millis(3000).ticks() + Time::from_millis(250).ticks() * 2 / 3)
    );
    assert!(Command::SeekWord.enabled(app));
    assert_eq!(app.transcription_review.transcripts.word, Some(green));
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(*app.root_project(), before);
    assert_eq!(app.state.selection, selection);
    let app = h.state_mut().as_mut().unwrap();
    let reached = app.state.playhead;
    assert!(!seek_word(app, red));
    assert!(!seek_word(app, blue));
    assert_eq!(app.state.playhead, reached);
    select_segment(app, fixture.record.segment_ids[1]);
    assert!(!Command::SeekWord.enabled(app));
    assert!(app.transcription_review.transcripts.word.is_none());
    select_segment(app, fixture.record.segment_ids[0]);
    assert!(seek_word(app, green));
    app.set_selection(vec![]);
    app.set_selection(selection);
    assert!(!Command::SeekWord.enabled(app));
    assert!(!seek_word(app, green));
    assert_eq!(*app.root_project(), before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"owned generated hash input; never decoded or played"
    );
    assert!(crate::palette_commands::all().contains(
        &crate::palette_commands::Command::Transcription(Command::SeekWord)
    ));
}

#[test]
fn word_point_inverse_refuses_excluded_and_unrepresentable_positions() {
    let mut clip = Clip::new(
        Time(100),
        Time(10),
        ClipSource::Color([0; 4]),
        Time(20),
        None,
    );
    clip.speed = Speed::from_ppm(1_500_000);
    assert_eq!(point_time(&clip, Time(19)), None);
    assert_eq!(point_time(&clip, Time(20)), Some(Time(100)));
    assert_eq!(point_time(&clip, Time(21)), Some(Time(101)));
    assert_eq!(point_time(&clip, Time(35)), None);
    clip.start = Time(i64::MAX);
    assert_eq!(point_time(&clip, Time(21)), None);
}
