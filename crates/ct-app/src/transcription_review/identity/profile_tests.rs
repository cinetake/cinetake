//! Declared-profile/metadata authority; no native recognition acceptance claim.
use super::*;
use crate::transcription_review::backend::{ModelProfile, RuntimeConfig};
use ct_model::{MediaId, MediaInfo, Project, Speed};

struct Fixture {
    _directory: tempfile::TempDir,
    model: PathBuf,
    vad: PathBuf,
}

fn fixture(source_millis: i64, clip_millis: i64) -> (Fixture, EditorApp) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("declared-source-only.wav");
    let model = directory.path().join("unverified-model");
    let vad = directory.path().join("unverified-vad");
    // A valid two-second generated WAV keeps unrelated cache work benign. The
    // declared durations below are deliberately independent admission inputs.
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&64_036_u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&16_000_u32.to_le_bytes());
    wav.extend_from_slice(&32_000_u32.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&64_000_u32.to_le_bytes());
    wav.resize(64_044, 0);
    std::fs::write(&path, &wav).unwrap();
    for file in [&model, &vad] {
        std::fs::write(file, b"owned metadata-only fixture").unwrap();
    }
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(1),
        name: "Declared source".into(),
        path,
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(source_millis),
            container: "wav".into(),
            video: vec![],
            audio: vec![ct_model::media::AudioStreamInfo {
                index: 0,
                sample_rate: 16_000,
                channels: 1,
                codec: "pcm_s16le".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: wav.len() as u64,
            is_still_image: false,
        },
        provenance: None,
    });
    let clip = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(clip_millis),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    app.set_selection(vec![clip]);
    app.transcription_review.runtime = Some(Arc::new(
        RuntimeConfig::installed(model.clone(), vad.clone()).unwrap(),
    ));
    (
        Fixture {
            _directory: directory,
            model,
            vad,
        },
        app,
    )
}

#[test]
fn selected_profile_bounds_speed_adjusted_span_without_relaxing_complete_source_cap() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (_fixture, mut app) = fixture(600_000, 60_000);
    assert!(eligible(&app).is_some());
    app.edit("One tick beyond small request", |project| {
        project.timeline.tracks[0].clips[0].duration = Time::from_millis(60_000) + Time(1);
        Ok(())
    })
    .unwrap();
    assert!(eligible(&app).is_none());
    app.transcription_review.profile = ModelProfile::LargeV3TurboQ8;
    assert!(eligible(&app).is_some());
    app.edit("Exactly 600 source seconds at 2x", |project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        // A retimed clip needs known source capacity. This metadata-only fixture
        // leaves 1 ms of capacity so the next edit reaches P4's own span guard.
        clip.source_len = Some(Time::from_millis(600_001));
        clip.duration = Time::from_millis(300_000);
        clip.speed = Speed::from_ppm(2_000_000);
        Ok(())
    })
    .unwrap();
    assert!(eligible(&app).is_some());
    app.edit(
        "Two source ticks beyond a single turbo request",
        |project| {
            project.timeline.tracks[0].clips[0].duration += Time(1);
            Ok(())
        },
    )
    .unwrap();
    // Since RC.9 Turbo recognizes a longer portion in windows (up to two hours).
    assert!(eligible(&app).is_some());
    app.transcription_review.profile = ModelProfile::SmallQ8;
    assert!(eligible(&app).is_none(), "Small keeps its request cap");
    let (_long_fixture, mut long) = fixture(600_001, 1000);
    assert!(
        eligible(&long).is_none(),
        "Small keeps the 600-second whole-source cap"
    );
    long.transcription_review.profile = ModelProfile::LargeV3TurboQ8;
    assert!(eligible(&long).is_some(), "Turbo admits a long source");
    let (_over_fixture, mut over) = fixture(LONG_SOURCE_MILLIS + 1, 1000);
    over.transcription_review.profile = ModelProfile::LargeV3TurboQ8;
    assert!(
        eligible(&over).is_none(),
        "whole declared source remains capped at two hours"
    );
    let (_span_fixture, mut span) = fixture(LONG_SOURCE_MILLIS, LONG_SOURCE_MILLIS);
    span.transcription_review.profile = ModelProfile::LargeV3TurboQ8;
    assert!(eligible(&span).is_some());
    span.edit("One tick beyond two hours", |project| {
        project.timeline.tracks[0].clips[0].duration += Time(1);
        Ok(())
    })
    .unwrap();
    assert!(eligible(&span).is_none(), "the portion is capped too");
    let (_short_fixture, short) = fixture(2000, 61_000);
    assert!(
        eligible(&short).is_some(),
        "short-source EOF intersection remains admitted"
    );
}

#[test]
fn stamp_refuses_same_paths_new_runtime_owner_and_mismatched_selected_profile() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (fixture, mut app) = fixture(2000, 2000);
    let before = app.root_project().clone();
    let stamp = Stamp::capture(&app).unwrap();
    assert!(stamp.current(&app));
    app.transcription_review.runtime = Some(Arc::new(
        RuntimeConfig::installed(fixture.model.clone(), fixture.vad.clone()).unwrap(),
    ));
    assert!(
        !stamp.current(&app),
        "equal config values do not revive a new Arc owner"
    );
    let replacement = Stamp::capture(&app).unwrap();
    app.transcription_review.profile = ModelProfile::LargeV3TurboQ8;
    assert!(!replacement.current(&app));
    assert!(
        Stamp::capture(&app).is_err(),
        "Small runtime cannot borrow Turbo admission"
    );
    app.transcription_review.runtime = Some(Arc::new(
        RuntimeConfig::installed_profile(ModelProfile::LargeV3TurboQ8, fixture.model, fixture.vad)
            .unwrap(),
    ));
    let turbo = Stamp::capture(&app).unwrap();
    assert!(turbo.current(&app));
    assert_eq!(
        turbo.request().runtime.profile(),
        ModelProfile::LargeV3TurboQ8
    );
    assert_eq!(app.root_project(), &before);
}

#[test]
fn turbo_requests_the_long_budget_only_beyond_ten_minutes() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use ct_engine::transcription::RequestLimit;
    for (source, clip, small, turbo) in [
        (
            2_000,
            2_000,
            Some(RequestLimit::Standard60),
            RequestLimit::Extended600,
        ),
        (
            600_000,
            60_000,
            Some(RequestLimit::Standard60),
            RequestLimit::Extended600,
        ),
        (600_001, 60_000, None, RequestLimit::Long7200),
        (3_600_000, 3_600_000, None, RequestLimit::Long7200),
    ] {
        let (fixture, mut app) = fixture(source, clip);
        match small {
            Some(limit) => assert_eq!(Stamp::capture(&app).unwrap().request().limit, limit),
            None => assert!(
                Stamp::capture(&app).is_err(),
                "{source} ms is not for Small"
            ),
        }
        app.transcription_review.profile = ModelProfile::LargeV3TurboQ8;
        app.transcription_review.runtime = Some(Arc::new(
            RuntimeConfig::installed_profile(
                ModelProfile::LargeV3TurboQ8,
                fixture.model.clone(),
                fixture.vad.clone(),
            )
            .unwrap(),
        ));
        assert_eq!(
            Stamp::capture(&app).unwrap().request().limit,
            turbo,
            "{source} ms source, {clip} ms clip"
        );
    }
}
