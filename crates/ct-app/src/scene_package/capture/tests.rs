//! Generated model/file checks; native output validation belongs to the caller.
use super::*;
use ct_engine::export::OutputFit;
use ct_media::{MuxOptions, RateControl};
use ct_model::{Clip, ClipSource, Group, Timeline};
use std::fs;

fn environment() -> RenderEnvironment {
    RenderEnvironment {
        renderer: "generated-renderer-build1-codec1-gpu1".into(),
        renderer_files: vec![],
        fonts: FontEnvironment {
            identity: "generated-no-fonts-test-environment".into(),
            files: vec![],
        },
    }
}
fn project() -> Project {
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(20_000),
                ClipSource::Color([20, 30, 40, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p
}
fn job() -> ExportJob {
    ExportJob {
        captions: CaptionExport::BurnIn,
        mux: MuxOptions {
            container: Container::Mp4,
            fast_start: true,
        },
        fit: OutputFit::Contain,
        path: "unused-output.mp4".into(),
        range: (Time::ZERO, Time::from_millis(1_000)),
        size: [64, 48],
        frame_rate: FrameRate::FPS_30,
        chapters: true,
        kind: ExportKind::Video {
            encoder: "libx264".into(),
            rate: RateControl::Quality(20),
            preset: Some("medium".into()),
            keyframe_interval: Some(60),
            audio: Some(AudioSettings {
                encoder: "aac".into(),
                sample_rate: 48_000,
                channels: 2,
                bitrate: Some(128_000),
            }),
            passes: PassMode::Single,
            software_fallback: None,
        },
        mark_synthetic: true,
    }
}
fn key(project: &Project, job: &ExportJob) -> String {
    Capture::new(project, job, Language::English, environment())
        .unwrap()
        .fingerprint(&AtomicBool::new(false))
        .unwrap()
        .fingerprint()
        .into()
}

#[test]
fn source_transcript_correction_does_not_invalidate_render_or_authored_take_identity() {
    use ct_model::transcript::*;
    let original = project();
    let render_key = key(&original, &job());
    let cancel = AtomicBool::new(false);
    let authored = authored_capture(&original, &cancel)
        .unwrap()
        .fingerprint()
        .to_owned();
    let mut with_analysis = original.clone();
    let id = TranscriptId::from_bytes([1; 16]).unwrap();
    let segment_id = TranscriptSegmentId::from_bytes([2; 16]).unwrap();
    let record = SourceTranscript::new(
        id,
        ct_model::MediaId(71),
        ct_model::AudioStreamInfo {
            index: 2,
            sample_rate: 16_000,
            channels: 1,
            codec: "pcm_s16le".into(),
            bit_rate: None,
            title: None,
        },
        TranscriptAnalysis {
            word_points: None,
            fingerprint: FileFingerprint {
                sha256: "a".repeat(64),
                bytes: 32_044,
            },
            provenance: TranscriptProvenance {
                language: "en".into(),
                engine_revision: "b".repeat(40),
                helper_build: "c".repeat(64),
                model_sha256: "d".repeat(64),
                vad_sha256: "e".repeat(64),
                decoder_policy: "continuous-v1".into(),
                recognition_policy: "source-v1".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::QuantizedConsistent,
                source_origin: Time::ZERO,
                source_frames: 16_000,
                retained_start: 0,
                retained_end: 16_000,
                requested_start: Time::ZERO,
                requested_end: Time::from_millis(1000),
            },
            segments: vec![TranscriptSegmentData {
                start_sample: 160,
                end_sample: 1600,
                original_text: "Original".into(),
                reviewed_text: "Reviewed".into(),
            }],
        },
        vec![segment_id],
    )
    .unwrap();
    with_analysis.transcripts.upsert(record, false).unwrap();
    assert_eq!(with_analysis.required_version(), 25);
    assert_eq!(key(&with_analysis, &job()), render_key);
    assert_eq!(
        authored_capture(&with_analysis, &cancel)
            .unwrap()
            .fingerprint(),
        authored
    );
    with_analysis
        .transcripts
        .correct_text(&id, &segment_id, 0, "Changed source notes".into())
        .unwrap();
    let reopened = Project::from_json(&with_analysis.to_json(None).unwrap(), None).unwrap();
    assert_eq!(reopened.transcripts, with_analysis.transcripts);
    assert_eq!(key(&reopened, &job()), render_key);
    assert_eq!(
        authored_capture(&reopened, &cancel).unwrap().fingerprint(),
        authored
    );
    let mut visibly_changed = reopened;
    visibly_changed.settings.background = [123, 45, 67, 255];
    assert_ne!(key(&visibly_changed, &job()), render_key);
}

#[test]
fn authored_take_state_is_separate_from_render_environment_and_retains_original_bytes() {
    let cancelled = AtomicBool::new(false);
    let directory = tempfile::tempdir().unwrap();
    let watermark = directory.path().join("owned.bin");
    fs::write(&watermark, b"original").unwrap();
    let mut original = project();
    original.settings.watermark = Some(ct_model::project::Watermark {
        enabled: false,
        path: watermark.clone(),
        ..Default::default()
    });
    let captured = authored_capture(&original, &cancelled).unwrap();
    let first = captured.fingerprint().to_owned();
    let mut counters = serde_json::to_value(&original).unwrap();
    counters["next_media_id"] = 9000.into();
    counters["timeline"]["next_id"] = 9001.into();
    let counters: Project = serde_json::from_value(counters).unwrap();
    assert_eq!(
        authored_capture(&counters, &cancelled)
            .unwrap()
            .fingerprint(),
        first
    );
    let mut changed = original.clone();
    changed.settings.background = [100, 90, 80, 255];
    assert_ne!(
        authored_capture(&changed, &cancelled)
            .unwrap()
            .fingerprint(),
        first
    );
    assert_eq!(
        authored_capture(&original, &cancelled)
            .unwrap()
            .fingerprint(),
        first
    );
    assert_ne!(
        key(&original, &job()),
        first,
        "authored-state key is not a render identity"
    );
    assert!(authored_capture(&original, &AtomicBool::new(true)).is_err());
    captured.verify(&cancelled).unwrap();
    drop(captured);
    fs::write(&watermark, b"modified").unwrap();
    assert_ne!(
        authored_capture(&original, &cancelled)
            .unwrap()
            .fingerprint(),
        first
    );
}

#[test]
fn b1_chapters_and_partial_final_frame_keep_three_distinct_clocks() {
    let mut p = project();
    p.settings.frame_rate = FrameRate::FPS_25;
    let mut job = job();
    job.range = (Time::from_millis(3_240), Time::from_millis(11_000));
    p.timeline.add_marker(Time::from_millis(3_000), "before");
    p.timeline.add_marker(Time::from_millis(3_500), "Alpha");
    p.timeline.add_marker(Time::from_millis(3_500), "Alpha");
    p.timeline.add_marker(Time::from_millis(3_500), "Beta");
    p.timeline.add_marker(Time::from_millis(4_000), "");
    p.timeline.add_marker(Time::from_millis(11_000), "excluded");
    let capture = Capture::new(&p, &job, Language::German, environment()).unwrap();
    assert_eq!(capture.project(), &p);
    let chapters = capture.chapters();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].start, Time(183_456_000));
    assert_eq!(chapters[0].title, "Alpha \u{b7} Beta");
    assert_eq!(chapters[1].start, Time(536_256_000));
    assert_eq!(chapters[1].title, "Kapitel 2");
    assert_eq!(chapters[1].end, Time(5_475_456_000));
    let expected = capture.expected_output();
    assert_eq!(expected.frames, 233);
    assert_eq!(expected.video_end, Time(5_480_160_000));
    assert_eq!(expected.audio_samples, 372_480);
    assert_eq!(expected.audio_end, Time(5_475_456_000));
    assert_eq!(expected.presentation_end, Time(5_480_160_000));
    assert_eq!(ct_engine::export::frame_count(&job), 233);
    assert_eq!(
        capture.render_job_at("new.mp4".into()).path,
        PathBuf::from("new.mp4")
    );
}

#[test]
fn render_identity_survives_allocator_only_undo_and_reopen_but_tracks_real_inputs() {
    let mut p = project();
    let child = Timeline::with_tracks(1);
    p.timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1_000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(1_000)),
            ),
        )
        .unwrap();
    let first = key(&p, &job());
    let mut wire = serde_json::to_value(&p).unwrap();
    wire["next_media_id"] = serde_json::json!(9000);
    wire["timeline"]["next_id"] = serde_json::json!(9001);
    wire["timeline"]["tracks"][1]["clips"][0]["source"]["Group"]["timeline"]["next_id"] =
        serde_json::json!(9002);
    let counter_only: Project = serde_json::from_value(wire).unwrap();
    assert_eq!(key(&counter_only, &job()), first);
    let reopened = Project::from_json(&counter_only.to_json(None).unwrap(), None).unwrap();
    assert_eq!(key(&reopened, &job()), first);
    let mut other_path = job();
    other_path.path = "another-store.mp4".into();
    assert_eq!(key(&p, &other_path), first);
    let mut changed = p.clone();
    changed.settings.background = [100, 20, 30, 255];
    assert_ne!(key(&changed, &job()), first);
    assert_eq!(
        key(&p, &job()),
        first,
        "return to captured A reuses its identity"
    );
    other_path.size = [128, 96];
    assert_ne!(key(&p, &other_path), first);
    let mut env = environment();
    env.fonts.identity.push('2');
    assert_ne!(
        Capture::new(&p, &job(), Language::English, env)
            .unwrap()
            .fingerprint(&AtomicBool::new(false))
            .unwrap()
            .fingerprint(),
        first
    );
}

#[test]
fn resource_inventory_includes_sidecar_custom_cursor_lut_watermark_and_fonts() {
    use ct_model::cursor_edit::CursorReplacement;
    let directory = tempfile::tempdir().unwrap();
    let paths: [PathBuf; 6] =
        std::array::from_fn(|i| directory.path().join(format!("generated-{i}.bin")));
    for (i, path) in paths.iter().enumerate() {
        fs::write(path, [i as u8; 8]).unwrap();
    }
    let mut p = project();
    // Metadata-only dependencies deliberately include resources outside the range.
    p.media.push(ct_model::MediaItem {
        id: ct_model::MediaId(1),
        path: paths[0].clone(),
        name: "generated".into(),
        info: ct_model::MediaInfo {
            duration: Time::ZERO,
            container: "generated".into(),
            video: vec![],
            audio: vec![],
            file_size: 8,
            is_still_image: false,
        },
        cursor: Some(paths[1].clone()),
        provenance: None,
    });
    p.settings.watermark = Some(ct_model::project::Watermark {
        enabled: false,
        path: paths[2].clone(),
        ..Default::default()
    });
    p.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: paths[3].clone(),
        hotspot: [0.0, 0.0],
    });
    p.timeline.tracks[0].clips[0].effects.lut = Some(ct_model::effects::LutFilter {
        path: paths[4].clone(),
        strength: 0.5,
    });
    let mut env = environment();
    env.fonts.files.push(paths[5].clone());
    let capture = Capture::new(&p, &job(), Language::English, env).unwrap();
    let result = capture.fingerprint(&AtomicBool::new(false)).unwrap();
    assert_eq!(result.resources().len(), 6);
    assert!(
        result
            .resources()
            .iter()
            .all(|r| r.bytes == 8 && r.sha256.len() == 64)
    );
    result.verify(&AtomicBool::new(false)).unwrap();
    assert_eq!(
        capture
            .fingerprint(&AtomicBool::new(true))
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::Interrupted
    );
    #[cfg(windows)]
    {
        assert!(fs::write(&paths[1], b"changed!").is_err());
        assert!(fs::remove_file(&paths[1]).is_err());
    }
    let original = result.fingerprint().to_owned();
    drop(result);
    drop(capture);
    fs::write(&paths[1], b"changed!").unwrap();
    let mut env = environment();
    env.fonts.files.push(paths[5].clone());
    assert_ne!(
        Capture::new(&p, &job(), Language::English, env)
            .unwrap()
            .fingerprint(&AtomicBool::new(false))
            .unwrap()
            .fingerprint(),
        original
    );
}

#[test]
fn invalid_clock_or_unspecified_environment_refuses_before_native_work() {
    let p = project();
    let mut invalid_job = job();
    invalid_job.range = (Time::ZERO, Time::MAX);
    assert!(Capture::new(&p, &invalid_job, Language::English, environment()).is_err());
    invalid_job = job();
    invalid_job.frame_rate = FrameRate::new(61, 1);
    assert!(
        Capture::new(&p, &invalid_job, Language::English, environment()).is_err(),
        "nonintegral frame tick policy"
    );
    invalid_job = job();
    invalid_job.size = [8192, 8192];
    assert!(Capture::new(&p, &invalid_job, Language::English, environment()).is_err());
    let mut env = environment();
    env.fonts.identity.clear();
    assert!(Capture::new(&p, &job(), Language::English, env).is_err());
}

#[test]
fn private_word_points_and_their_format_bump_are_absent_from_both_capture_identities() {
    use ct_model::transcript::TranscriptWordId;
    let original = project();
    let render_key = key(&original, &job());
    let cancel = AtomicBool::new(false);
    let authored = authored_capture(&original, &cancel)
        .unwrap()
        .fingerprint()
        .to_owned();
    let original_projection = identity::authored_json(&original.to_json(None).unwrap()).unwrap();
    let (word_fixture, _) = crate::asset_library::transcript_tests::word_project(71);
    let mut private = original.clone();
    private.transcripts = word_fixture.transcripts;
    let before = private.clone();
    assert_eq!(private.required_version(), 26);
    let stored_json = private.to_json(None).unwrap();
    let persisted: serde_json::Value = serde_json::from_str(&stored_json).unwrap();
    assert_eq!(persisted["version"], 26);
    assert!(persisted["transcripts"][0]["analysis"]["word_points"].is_object());
    assert_eq!(Project::from_json(&stored_json, None).unwrap(), private);

    let projection = identity::authored_json(&stored_json).unwrap();
    assert_eq!(projection, original_projection);
    let public: serde_json::Value = serde_json::from_slice(&projection).unwrap();
    assert!(public.get("transcripts").is_none());
    assert_eq!(public["version"], original.required_version());
    assert_eq!(key(&private, &job()), render_key);
    assert_eq!(
        authored_capture(&private, &cancel).unwrap().fingerprint(),
        authored
    );

    // One alternate private snapshot changes identity, text and timing together;
    // none is picture/audio/caption content or a reason to re-render the take.
    let mut changed = persisted;
    changed["transcripts"][0]["word_ids"][0] = TranscriptWordId::from_bytes([77; 16])
        .unwrap()
        .as_hex()
        .into();
    changed["transcripts"][0]["analysis"]["segments"][0]["original_text"] =
        "Another private source".into();
    changed["transcripts"][0]["analysis"]["segments"][0]["reviewed_text"] =
        "Other private correction".into();
    changed["transcripts"][0]["analysis"]["word_points"]["anchors"][0]["native_point_cs"] =
        2.into();
    let changed = Project::from_json(&changed.to_string(), None).unwrap();
    assert_ne!(changed.transcripts, private.transcripts);
    assert_eq!(changed.required_version(), 26);
    assert_eq!(
        identity::authored_json(&changed.to_json(None).unwrap()).unwrap(),
        original_projection
    );
    assert_eq!(key(&changed, &job()), render_key);
    assert_eq!(
        authored_capture(&changed, &cancel).unwrap().fingerprint(),
        authored
    );
    assert_eq!(private, before);
    assert_eq!(private.to_json(None).unwrap(), stored_json);
}
