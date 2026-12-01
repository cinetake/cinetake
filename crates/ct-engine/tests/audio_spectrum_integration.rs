//! Real generated media through the canonical mixer and retained spectrum API.
use ct_engine::audio_levels::{
    AnalysisConfig, LevelEvaluator, PayloadMode, SpectrumBands, StereoEnvelope, WINDOW_BUCKETS,
};
use ct_model::{FrameRate, Project, Time};

#[path = "audio_spectrum_integration/benchmark.rs"]
mod benchmark;
use std::sync::Arc;

#[path = "audio_envelopes_integration/oracle.rs"]
mod envelope_oracle;
#[path = "audio_spectrum_integration/fixture.rs"]
mod fixture;
#[path = "audio_spectrum_integration/oracle.rs"]
mod oracle;
#[path = "audio_spectrum_integration/processed.rs"]
mod processed;
#[path = "audio_levels_integration/support.rs"]
mod support;
#[path = "audio_spectrum_integration/worker.rs"]
mod worker;

use fixture::ToneFixture;
use support::{BUCKET, at_bucket_end, reference_pcm};

pub fn config(limit: usize) -> AnalysisConfig {
    AnalysisConfig {
        mode: PayloadMode::Spectrum,
        max_buckets: limit,
    }
}

pub fn evaluator(project: Arc<Project>, limit: usize) -> LevelEvaluator {
    LevelEvaluator::with_config(project, config(limit)).unwrap()
}

fn expected_height(amplitude: f64) -> f32 {
    ((20.0 * amplitude.log10() + 96.0) / 120.0) as f32
}

#[test]
fn native_coherent_tones_preserve_stereo_band_identity_and_actual_mixer_gain() {
    let fixture = ToneFixture::new(2, false);
    let mut project = fixture.project();
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let mut levels = evaluator(Arc::new(project.clone()), 220);
    let snapshot = levels
        .evaluate_spectrum(at_bucket_end(10), || false)
        .unwrap();
    let expected_peaks = support::peaks(&reference_pcm(
        Arc::new(project.clone()),
        0,
        10 * BUCKET,
        137,
    ));
    support::near(
        levels.cached(at_bucket_end(10)).unwrap().0,
        expected_peaks[9],
        "spectrum mode preserves the existing peak projection",
    );
    let bands = snapshot.bands.unwrap();
    // FFT bins 36 and 84 lie well inside bands 16 and 20 respectively.
    let heights = bands.normalized();
    assert!((heights[0][16] - expected_height(0.25 * 0.25)).abs() < 0.000_05);
    assert!((heights[1][20] - expected_height(0.0625 * 0.25)).abs() < 0.000_05);
    assert!(bands.0[0][20] <= 1 && bands.0[1][16] <= 1);
    let later = levels
        .evaluate_spectrum(at_bucket_end(120), || false)
        .unwrap()
        .bands
        .unwrap();
    assert!(later.0[0][24] > bands.0[0][24]);
    assert!(later.0[1][31] > bands.0[1][31]);
    assert_eq!(levels.cached_spectrum(at_bucket_end(10)).unwrap(), snapshot);

    project.timeline.tracks[0].muted = true;
    let muted = evaluator(Arc::new(project), 10)
        .evaluate_spectrum(at_bucket_end(10), || false)
        .unwrap();
    assert_eq!(muted.bands, Some(SpectrumBands::default()));
    assert_eq!(muted.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
    let antiphase = ToneFixture::new(2, true);
    let bands = evaluator(Arc::new(antiphase.project()), 10)
        .evaluate_spectrum(at_bucket_end(10), || false)
        .unwrap()
        .bands
        .unwrap();
    assert_eq!(bands.0[0], bands.0[1]);
    assert!(
        bands.0[0][16] > 40_000,
        "opposite channels must remain active"
    );
}

#[test]
fn warmup_bucket_endpoints_backward_lookup_and_video_fps_never_use_future_spectra() {
    let fixture = ToneFixture::new(2, false);
    let project = fixture.project();
    let pcm = reference_pcm(Arc::new(project.clone()), 0, 220 * BUCKET, 137);
    let expected = oracle::expected(&pcm);
    for fps in [
        FrameRate::FPS_23_976,
        FrameRate::FPS_30,
        FrameRate::FPS_59_94,
    ] {
        let mut project = project.clone();
        project.settings.frame_rate = fps;
        let mut levels = evaluator(Arc::new(project), 220);
        for at in [Time::from_millis(-1), Time::ZERO, Time::from_millis(9)] {
            let early = levels.evaluate_spectrum(at, || false).unwrap();
            assert_eq!(early.bands, None);
            assert_eq!(early.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
        }
        for count in [4, 5, 100, 101, 105, 120, 220, 1, 4, 5, 99, 101] {
            let snapshot = levels
                .evaluate_spectrum(at_bucket_end(count), || false)
                .unwrap();
            oracle::assert_snapshot(&snapshot, &expected[count - 1], "canonical frame endpoint");
            let inside = at_bucket_end(count + 1) - Time::from_ticks(1);
            assert_eq!(levels.cached_spectrum(inside), Some(snapshot));
        }
        assert_eq!(levels.completed_buckets(), 220);
        assert_eq!(
            levels.cached_spectrum(Time::from_millis(49)).unwrap().bands,
            None
        );
        assert_eq!(
            levels.cached_spectrum(at_bucket_end(220)).unwrap().bands,
            Some(SpectrumBands::default())
        );
    }
}
