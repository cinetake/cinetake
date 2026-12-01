//! Generated media through the real source adapter; no devices or user files.
use std::sync::Arc;

use ct_engine::audio_levels::{
    AnalysisConfig, AnalysisSource, LevelError, LevelEvaluator, PayloadMode, SpectrumSnapshot,
    StereoEnvelope, StereoPeak, WINDOW_BUCKETS,
};
use ct_engine::mixer::{TrackBusError, TrackBusMixer};
use ct_model::{Project, Time, TrackId};

#[path = "audio_track_analysis/controls.rs"]
mod controls;
#[path = "audio_envelopes_integration/oracle.rs"]
mod envelope_oracle;
#[path = "audio_track_analysis/history.rs"]
mod history;
#[path = "audio_spectrum_integration/oracle.rs"]
mod oracle;
#[path = "audio_levels_integration/support.rs"]
mod support;
use support::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm};

fn config(mode: PayloadMode, limit: usize) -> AnalysisConfig {
    AnalysisConfig {
        mode,
        max_buckets: limit,
    }
}

fn bus_pcm(project: Arc<Project>, track: TrackId, buckets: usize) -> Vec<f32> {
    project.timeline.validate().unwrap();
    project.validate_media_references().unwrap();
    let mut bus = TrackBusMixer::new(project, RATE, track).unwrap();
    let mut output = vec![f32::NAN; buckets * BUCKET * 2];
    for start in (0..buckets * BUCKET).step_by(137) {
        let end = (start + 137).min(buckets * BUCKET);
        bus.render_interruptible(start as u64, &mut output[start * 2..end * 2], || false)
            .unwrap();
    }
    assert_eq!(bus.position(), (buckets * BUCKET) as u64);
    output
}

fn routed_project(fixture: &Fixture) -> Project {
    let mut project = fixture.project();
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let mut other = project.timeline.tracks[0].clips[0].clone();
    other.audio.volume.value = 2.0;
    project.timeline.insert_clip(1, other).unwrap();
    project
}

fn assert_summary(
    levels: &mut LevelEvaluator,
    mode: PayloadMode,
    count: usize,
    expected: &SpectrumSnapshot,
) {
    let at = at_bucket_end(count);
    let wanted = expected.window[WINDOW_BUCKETS - 1].peak();
    match mode {
        PayloadMode::Peaks => near(
            levels.evaluate(at, || false).unwrap().0,
            wanted.0,
            "selected peak",
        ),
        PayloadMode::Waveform => envelope_oracle::assert_window(
            &levels.evaluate_window(at, || false).unwrap(),
            &expected.window,
            "selected envelope",
        ),
        PayloadMode::Spectrum => oracle::assert_snapshot(
            &levels.evaluate_spectrum(at, || false).unwrap(),
            expected,
            "selected spectrum",
        ),
    }
    near(
        levels.cached(at).unwrap().0,
        wanted.0,
        "same-source peak projection",
    );
}

#[test]
fn explicit_root_source_routes_every_payload_without_changing_composition_defaults() {
    let fixture = Fixture::new(2);
    let project = Arc::new(routed_project(&fixture));
    let track = project.timeline.tracks[0].id;
    let raw = bus_pcm(project.clone(), track, 220);
    let expected = oracle::expected(&raw);
    let combined = reference_pcm(project.clone(), 0, 220 * BUCKET, 137);
    let expected_composition = oracle::expected(&combined);
    near(
        peaks(&raw)[9],
        [0.03125, 0.0078125],
        "independent selected gain sentinel",
    );
    near(
        peaks(&combined)[9],
        [0.28125, 0.0703125],
        "independent combined sentinel",
    );
    assert_ne!(
        expected[9].bands, expected_composition[9].bands,
        "FFT routing must be observable"
    );
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        let settings = config(mode, 220);
        let mut selected = LevelEvaluator::with_source(
            project.clone(),
            AnalysisSource::RootTrackPreMaster(track),
            settings,
        )
        .unwrap();
        let mut ordinary = LevelEvaluator::with_config(project.clone(), settings).unwrap();
        let mut explicit =
            LevelEvaluator::with_source(project.clone(), AnalysisSource::Composition, settings)
                .unwrap();
        assert_eq!(
            selected.evaluate(Time::from_millis(9), || false),
            Ok(StereoPeak::default())
        );
        for count in [1, 4, 5, 10, 100, 101, 120, 200, 220, 4, 99, 201] {
            assert_summary(&mut selected, mode, count, &expected[count - 1]);
            assert_summary(&mut ordinary, mode, count, &expected_composition[count - 1]);
            assert_summary(&mut explicit, mode, count, &expected_composition[count - 1]);
            assert_eq!(
                selected.cached(at_bucket_end(count + 1) - Time(1)),
                selected.cached(at_bucket_end(count))
            );
        }
        assert_eq!(selected.completed_buckets(), 220);
        assert_eq!(ordinary.completed_buckets(), 220);
        assert_eq!(explicit.completed_buckets(), 220);
        assert_eq!(selected.cached(at_bucket_end(221)), None);
        if mode == PayloadMode::Spectrum {
            assert_eq!(
                selected.cached_spectrum(at_bucket_end(4)).unwrap().bands,
                None
            );
            assert!(
                selected
                    .cached_spectrum(at_bucket_end(5))
                    .unwrap()
                    .bands
                    .is_some()
            );
        }
    }
    let mut original = LevelEvaluator::new(project, 20).unwrap();
    near(
        original.evaluate(at_bucket_end(10), || false).unwrap().0,
        [0.28125, 0.0703125],
        "unchanged constructor",
    );
}

#[test]
fn missing_root_source_is_rejected_even_with_zero_budget_before_known_startup() {
    let project = Arc::new(Project::default());
    let valid = project.timeline.tracks[0].id;
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        assert_eq!(
            LevelEvaluator::with_source(
                project.clone(),
                AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX)),
                config(mode, 0)
            )
            .err(),
            Some(LevelError::Source(TrackBusError::MissingTrack))
        );
        assert_eq!(
            LevelEvaluator::with_source(
                project.clone(),
                AnalysisSource::RootTrackPreMaster(TrackId(u64::MAX)),
                config(mode, usize::MAX)
            )
            .err(),
            Some(LevelError::InvalidBudget),
            "budget validation precedes source state"
        );
        let mut zero = LevelEvaluator::with_source(
            project.clone(),
            AnalysisSource::RootTrackPreMaster(valid),
            config(mode, 0),
        )
        .unwrap();
        assert_eq!(
            zero.evaluate(Time::ZERO, || false),
            Ok(StereoPeak::default())
        );
        assert_eq!(
            zero.evaluate(at_bucket_end(1), || false),
            Err(LevelError::CacheLimit {
                requested: 1,
                limit: 0
            })
        );
        assert_eq!(
            zero.evaluate(Time::ZERO, || false),
            Ok(StereoPeak::default())
        );
        assert_eq!(zero.completed_buckets(), 0);
    }
}
