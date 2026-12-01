//! Actual app transactions with generated source identity; no recognition or decoder claim.
use super::*;
use ct_model::captions::{CaptionFade, CaptionFormat, CaptionId, CaptionTrack, CaptionTypewriter};
use ct_model::transcript::*;
use ct_model::{ClipId, MediaId, MediaInfo, MediaItem, Speed};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
struct Fixture {
    directory: tempfile::TempDir,
    path: std::path::PathBuf,
    bytes: Vec<u8>,
    record: SourceTranscript,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated-append-source.bin");
        let bytes = b"Generated identity bytes; timing/stream declarations are controller fixtures, not decoded speech.".to_vec();
        std::fs::write(&path, &bytes).unwrap();
        let pin = verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
        let origin = Time(37);
        let record = SourceTranscript::new(
            TranscriptId::from_bytes([1; 16]).unwrap(),
            MediaId(1),
            ct_model::media::AudioStreamInfo {
                index: 7,
                sample_rate: 16_000,
                channels: 1,
                codec: "declared-only".into(),
                bit_rate: None,
                title: None,
            },
            TranscriptAnalysis {
                word_points: None,
                fingerprint: pin.fingerprint().clone(),
                provenance: TranscriptProvenance {
                    language: "en".into(),
                    engine_revision: "a".repeat(40),
                    helper_build: "b".repeat(64),
                    model_sha256: "c".repeat(64),
                    vad_sha256: "d".repeat(64),
                    decoder_policy: "synthetic".into(),
                    recognition_policy: "synthetic".into(),
                },
                timing: TranscriptTiming {
                    rate: 16_000,
                    precision: TranscriptTimingPrecision::Exact,
                    source_origin: origin,
                    source_frames: 32_000,
                    retained_start: 0,
                    retained_end: 32_000,
                    requested_start: origin,
                    requested_end: origin + ms(2000),
                },
                segments: vec![
                    TranscriptSegmentData {
                        start_sample: 4000,
                        end_sample: 12_000,
                        original_text: "Raw first".into(),
                        reviewed_text: " Corrected <first>\n界 ".into(),
                    },
                    TranscriptSegmentData {
                        start_sample: 20_000,
                        end_sample: 28_000,
                        original_text: "Raw second".into(),
                        reviewed_text: "Corrected second".into(),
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
            bytes,
            record,
        }
    }
    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: self.record.media,
            path: self.path.clone(),
            name: "Generated source".into(),
            cursor: None,
            info: MediaInfo {
                duration: ms(2000),
                container: "declared".into(),
                video: Vec::new(),
                audio: vec![self.record.stream.clone()],
                file_size: self.bytes.len() as u64,
                is_still_image: false,
            },
            provenance: None,
        });
        project
            .transcripts
            .upsert(self.record.clone(), false)
            .unwrap();
        let mut clip = Clip::new(
            ms(3000) + Time(13),
            ms(750),
            ClipSource::Media {
                media: self.record.media,
                video_stream: None,
                audio_stream: Some(self.record.stream.index),
            },
            ms(500) + Time(37),
            Some(ms(2000) + Time(37)),
        );
        clip.speed = Speed::from_ppm(2_000_000);
        clip.audio.keep_pitch = false;
        clip.name = Some("Keep original clip".into());
        let id = project.timeline.insert_clip(0, clip).unwrap();
        project.timeline.captions = CaptionTrack::parse(
            "WEBVTT\r\n\r\nmanual-id\r\n00:00:00.000 --> 00:00:00.100 align:start\r\nManual literal <cue>\r\n",
            CaptionFormat::WebVtt,
        ).unwrap();
        let cue = &mut project.timeline.captions.cues[0];
        cue.id = CaptionId(u64::MAX);
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
        cue.style.text.bold = true;
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![id]);
        app.state.playhead = ms(3500) + Time(17);
        app.state.timeline.range = Some((Time(23), Time(193)));
        self.authorize(&mut app);
        app
    }
    fn authorize(&self, app: &mut EditorApp) {
        super::super::open(app);
        super::super::select_record(app, self.record.id);
        let view = &app.transcription_review.transcripts;
        let selected = view.segment.unwrap();
        let text = app
            .root_project()
            .transcripts
            .get(&self.record.id)
            .unwrap()
            .segment(&selected)
            .unwrap()
            .reviewed_text
            .clone();
        app.transcription_review.transcripts.text = text;
        let stamp = authority::Stamp::capture(app, self.record.id).unwrap();
        let pin = verification::SourcePin::open(&self.path, &AtomicBool::new(false)).unwrap();
        assert_eq!(pin.fingerprint(), &self.record.analysis.fingerprint);
        app.transcription_review.transcripts.verified = Some((stamp, Arc::new(pin)));
    }
    fn span(&self, app: &mut EditorApp) {
        super::super::select_segment(app, self.record.segment_ids[0]);
        assert!(span_review::mark_start(app));
        super::super::select_segment(
            app,
            self.record.segment_ids[self.record.segment_ids.len() - 1],
        );
        assert!(span_review::mark_end(app));
    }
}
fn history(app: &EditorApp) -> (Project, Option<u64>, Option<u64>, u64, bool) {
    (
        app.root_project().clone(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
    )
}
fn selected_clip(app: &EditorApp) -> ClipId {
    app.state.selection[0]
}

#[test]
fn saved_corrected_caption_append_preserves_manual_lane_exact_mapping_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    fixture.span(&mut app);
    assert!(
        span_review::preview(&mut app),
        "an owned visible span range is preserved by append"
    );
    let before = history(&app);
    let selection = app.state.selection.clone();
    let playhead = app.state.playhead;
    let range = app.state.timeline.range;
    let player_time = app.player.position();
    assert!(can_prepare(&app));
    assert!(prepare(&mut app, &ctx));
    assert_eq!(history(&app), before, "Prepare is only a session draft");
    assert_eq!(
        rows(&app).unwrap(),
        &[
            Row {
                start: ms(3000) + Time(13),
                end: ms(3125) + Time(13),
                text: fixture.record.analysis.segments[0].reviewed_text.clone(),
                included: true,
                clipped_to_trim: true
            },
            Row {
                start: ms(3375) + Time(13),
                end: ms(3625) + Time(13),
                text: fixture.record.analysis.segments[1].reviewed_text.clone(),
                included: true,
                clipped_to_trim: false
            },
        ]
    );
    assert!(set_included(&mut app, 1, false));
    assert!(!set_included(&mut app, 1, false));
    assert!(set_text(
        &mut app,
        0,
        " Explicit\neditable <caption> 界 ".into()
    ));
    let draft = state(&app).rows.clone();
    assert!(!set_text(&mut app, 0, draft[0].text.clone()));
    assert_eq!(history(&app), before);
    assert!(can_apply(&app));
    assert!(apply(&mut app, &ctx));
    assert!(!is_open(&app));
    let after = app.root_project().clone();
    assert_eq!(
        after.transcripts, before.0.transcripts,
        "draft correction never edits the saved source record"
    );
    let mut expected = before.0.clone();
    let added = expected
        .timeline
        .captions
        .add(draft[0].start, draft[0].end, draft[0].text.clone());
    assert_eq!(after, expected);
    assert_ne!(added, CaptionId(u64::MAX));
    assert_eq!(
        after.timeline.captions.cue(CaptionId(u64::MAX)),
        before.0.timeline.captions.cue(CaptionId(u64::MAX))
    );
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.player.position(), player_time);
    let applied = history(&app);
    assert!(
        !apply(&mut app, &ctx),
        "the accepted draft is consumed once"
    );
    assert_eq!(history(&app), applied);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert_eq!(
        app.doc.editor.undo_id(),
        before.1,
        "all appended rows are one history entry"
    );
    assert!(
        !apply(&mut app, &ctx),
        "Undo cannot resurrect a consumed append"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
    let saved = fixture.directory.path().join("appended-captions.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &after
    );
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.bytes);
}

#[test]
fn caption_append_refuses_dirty_correction_unmapped_submillisecond_and_oversized_drafts() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..4 {
        let mut fixture = Fixture::new();
        match reason {
            0 => {}
            1 => {
                fixture.record.analysis.segments[0].start_sample = 0;
                fixture.record.analysis.segments[0].end_sample = 1000;
            }
            2 => {
                fixture.record.analysis.segments[0].start_sample = 8000;
                fixture.record.analysis.segments[0].end_sample = 8008;
            }
            _ => fixture.record.analysis.segments[0].reviewed_text = "x".repeat(MAX_ROW_BYTES + 1),
        }
        fixture.record.validate().unwrap();
        let ctx = Context::default();
        let mut app = fixture.app(&ctx);
        if reason == 0 {
            app.transcription_review
                .transcripts
                .text
                .push_str(" NOT accepted");
        }
        let before = history(&app);
        assert!(!prepare(&mut app, &ctx), "reason {reason}");
        assert!(!can_apply(&app));
        assert!(!is_open(&app));
        assert_eq!(history(&app), before);
        assert_eq!(
            app.project().timeline.captions.cues.len(),
            1,
            "no widening/partial append"
        );
        if reason == 0 {
            assert!(
                app.transcription_review
                    .transcripts
                    .text
                    .ends_with(" NOT accepted")
            );
        }
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    fixture.span(&mut app);
    let before = history(&app);
    assert!(prepare(&mut app, &ctx));
    let exact = format!("{}a", "界".repeat(1365));
    assert_eq!(exact.len(), MAX_ROW_BYTES);
    assert!(set_text(&mut app, 0, exact.clone()));
    assert!(!set_text(&mut app, 0, "界".repeat(1366)));
    assert_eq!(
        rows(&app).unwrap()[0].text,
        exact,
        "oversize bytes refuse without truncation"
    );
    assert!(set_text(&mut app, 0, " \n\t ".into()));
    assert!(!can_apply(&app));
    assert!(!apply(&mut app, &ctx));
    assert!(set_included(&mut app, 0, false));
    assert!(
        can_apply(&app),
        "only explicit exclusion can omit the empty row"
    );
    assert!(set_included(&mut app, 1, false));
    assert!(!can_apply(&app));
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), before);
    let chunk = "x".repeat(MAX_ROW_BYTES);
    assert!(text_budget(std::iter::repeat_n(chunk.as_str(), 16)).is_ok());
    assert!(
        text_budget(std::iter::repeat_n(chunk.as_str(), 16).chain(std::iter::once("x"))).is_err()
    );
    assert!(!interval(Time::ZERO, Time::ZERO));
    assert!(!interval(Time(-1), ms(1)));
    assert!(!interval(Time(i64::MAX - 1), Time::MAX));
    assert!(interval(Time(i64::MAX - ms(1).ticks()), Time::MAX));
    close(&mut app);
    let mut many = Fixture::new();
    many.record.analysis.segments = vec![many.record.analysis.segments[1].clone(); MAX_ROWS + 1];
    many.record.segment_ids = (0..=MAX_ROWS)
        .map(|index| TranscriptSegmentId::from_bytes([index as u8 + 10; 16]).unwrap())
        .collect();
    many.record.validate().unwrap();
    let mut app = many.app(&ctx);
    many.span(&mut app);
    let before = history(&app);
    assert!(!can_prepare(&app));
    assert!(!prepare(&mut app, &ctx));
    assert_eq!(
        history(&app),
        before,
        "65 explicitly marked rows cannot silently drop one"
    );
}

#[test]
fn caption_append_owner_lane_library_locks_segment_and_range_aba_are_sticky() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..9 {
        let fixture = Fixture::new();
        let ctx = Context::default();
        let mut app = fixture.app(&ctx);
        fixture.span(&mut app);
        assert!(prepare(&mut app, &ctx));
        let id = selected_clip(&app);
        match reason {
            0 => {
                app.doc.editor = app.doc.editor.clone();
            }
            1 => app
                .doc
                .editor
                .apply_untracked(|p| p.timeline.tracks[0].locked = true),
            2 => app.media.reset_for(app.doc.root_project()),
            3 => {
                app.edit("Change manual caption lane", |p| {
                    p.timeline.captions.cues[0].text.push_str(" changed");
                    Ok(())
                })
                .unwrap();
                assert!(app.doc.editor.undo());
            }
            4 => {
                app.set_selection(Vec::new());
                app.set_selection(vec![id]);
            }
            5 => {
                super::super::select_segment(&mut app, fixture.record.segment_ids[0]);
                super::super::select_segment(&mut app, fixture.record.segment_ids[1]);
            }
            6 => {
                assert!(
                    span_review::mark_end(&mut app),
                    "same fresh range remains valid"
                );
                assert!(can_apply(&app));
                // Isolate the range hook from the independent select_segment hook.
                app.transcription_review.transcripts.segment = Some(fixture.record.segment_ids[0]);
                app.transcription_review.transcripts.text =
                    fixture.record.analysis.segments[0].reviewed_text.clone();
                assert!(span_review::mark_end(&mut app));
                app.transcription_review.transcripts.segment = Some(fixture.record.segment_ids[1]);
                app.transcription_review.transcripts.text =
                    fixture.record.analysis.segments[1].reviewed_text.clone();
                assert!(span_review::mark_end(&mut app));
            }
            7 => {
                app.doc.editor.apply_untracked(|p| {
                    let ClipSource::Media { audio_stream, .. } =
                        &mut p.timeline.tracks[0].clips[0].source
                    else {
                        unreachable!()
                    };
                    *audio_stream = Some(99);
                });
            }
            _ => {
                let stamp = authority::Stamp::capture(&app, fixture.record.id).unwrap();
                let pin =
                    verification::SourcePin::open(&fixture.path, &AtomicBool::new(false)).unwrap();
                app.transcription_review.transcripts.verified = Some((stamp, Arc::new(pin)));
            }
        }
        let after = history(&app);
        assert!(!can_apply(&app), "reason {reason}");
        assert!(!apply(&mut app, &ctx), "reason {reason}");
        assert_eq!(
            history(&app),
            after,
            "refusal never appends a stale caption"
        );
        assert!(!is_open(&app));
        assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.bytes);
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    fixture.span(&mut app);
    app.doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[0].name = Some("New metadata owner".into()));
    fixture.authorize(&mut app);
    assert!(span_review::has_marks(&app));
    assert_eq!(span_review::markers(&app), (None, None));
    let before = history(&app);
    assert!(
        !prepare(&mut app, &ctx),
        "stale marks cannot fall back to current segment"
    );
    assert_eq!(history(&app), before);
}

#[test]
fn out_of_order_imported_lane_accepts_append_and_keeps_every_existing_cue() {
    // Merged or multi-speaker exports are not always in time order, and import
    // keeps the file order until the first edit.
    let mut project = Project::default();
    project.timeline.captions = CaptionTrack::parse(
        "2\n00:00:05,000 --> 00:00:06,000\nB later\n\n1\n00:00:01,000 --> 00:00:02,000\nA earlier\n",
        CaptionFormat::Srt,
    )
    .unwrap();
    let before = project.timeline.captions.clone();
    let rows = [Row {
        start: ms(3000),
        end: ms(4000),
        text: "Appended".into(),
        included: true,
        clipped_to_trim: false,
    }];
    assert!(append(&mut project, &rows).is_ok());
    let lane = &project.timeline.captions;
    assert_eq!(
        lane.cues
            .iter()
            .map(|cue| cue.text.as_str())
            .collect::<Vec<_>>(),
        ["A earlier", "Appended", "B later"]
    );
    assert_eq!(lane.cues.len(), before.cues.len() + 1);
    for cue in &before.cues {
        assert_eq!(lane.cue(cue.id), Some(cue), "existing cue stays unchanged");
    }
}
