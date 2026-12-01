//! Public signed envelopes against generated PCM and independent real-mixer pulls.

use std::sync::Arc;

use ct_engine::audio_levels::{
    AnalysisConfig, LevelEvaluator, PayloadMode, StereoEnvelope, WINDOW_BUCKETS,
};
use ct_model::{Project, Time};

#[path = "audio_envelopes_integration/benchmark.rs"]
mod benchmark;
#[path = "audio_envelopes_integration/driver.rs"]
mod driver;
#[path = "audio_envelopes_integration/fixture.rs"]
mod fixture;
#[path = "audio_envelopes_integration/oracle.rs"]
mod oracle;
#[path = "audio_envelopes_integration/processed.rs"]
mod processed;
#[path = "audio_envelopes_integration/worker.rs"]
mod worker;
// Include the existing generated-media helpers once, not via duplicate nested modules.
#[path = "audio_levels_integration/support.rs"]
mod support;

use fixture::SignedFixture;
use oracle::{assert_envelope, assert_window, envelopes, reference_window};
use support::{BUCKET, at_bucket_end, peaks, reference_pcm};

fn config(max_buckets: usize) -> AnalysisConfig {
    AnalysisConfig {
        mode: PayloadMode::Waveform,
        max_buckets,
    }
}

fn evaluator(project: Arc<Project>, limit: usize) -> LevelEvaluator {
    LevelEvaluator::with_config(project, config(limit)).unwrap()
}

#[test]
fn signed_dc_and_boundary_impulses_survive_complete_bucket_and_window_mapping() {
    let fixture = SignedFixture::new();
    let project = Arc::new(fixture.project());
    let pcm = reference_pcm(project.clone(), 0, 350 * BUCKET, 137);
    let expected = envelopes(&pcm);
    // Analytic sentinels are independent of both envelope reducers. These impulses
    // lie at samples 479 and 480, on opposite sides of a complete-bucket boundary.
    let sentinels = [
        StereoEnvelope {
            min: [-0.75, -0.03125],
            max: [0.125, 0.5],
        },
        StereoEnvelope {
            min: [-0.0625, -0.625],
            max: [0.875, 0.25],
        },
        StereoEnvelope {
            min: [-0.25, -0.0625],
            max: [-0.25, -0.0625],
        },
        StereoEnvelope {
            min: [0.5, 0.125],
            max: [0.5, 0.125],
        },
    ];
    assert_eq!(&expected[..4], &sentinels);
    let mut levels = evaluator(project.clone(), 350);
    let silence = [StereoEnvelope::default(); WINDOW_BUCKETS];
    for at in [Time::from_millis(-10), Time::ZERO, Time::from_millis(9)] {
        assert_eq!(levels.evaluate_window(at, || false).unwrap(), silence);
    }
    assert_eq!(levels.completed_buckets(), 0);
    let first = levels.evaluate_window(at_bucket_end(1), || false).unwrap();
    assert_eq!(&first[..99], &silence[..99]);
    assert_eq!(first[99], sentinels[0]);
    assert_eq!(
        levels
            .evaluate_window(Time::from_millis(19), || false)
            .unwrap(),
        first
    );
    let second = levels.evaluate_window(at_bucket_end(2), || false).unwrap();
    assert_eq!(&second[..98], &silence[..98]);
    assert_eq!(&second[98..], &sentinels[..2]);
    levels
        .evaluate_window(at_bucket_end(350), || false)
        .unwrap();
    let reference_peaks = peaks(&pcm);
    let mut old_bars = LevelEvaluator::new(project, 350).unwrap();
    old_bars.evaluate(at_bucket_end(350), || false).unwrap();
    for (index, envelope) in expected.iter().copied().enumerate() {
        let at = at_bucket_end(index + 1);
        assert_envelope(
            levels.cached_envelope(at).unwrap(),
            envelope,
            "signed cache",
        );
        support::near(
            envelope.peak().0,
            reference_peaks[index],
            "envelope peak projection",
        );
        support::near(
            levels.cached(at).unwrap().0,
            reference_peaks[index],
            "derived peak",
        );
        assert_eq!(
            levels.cached(at),
            old_bars.cached(at),
            "existing bars must retain their signal"
        );
    }
    for count in [4, 99, 100, 101, 150, 200, 201, 250, 300, 350, 17] {
        assert_window(
            &levels
                .evaluate_window(at_bucket_end(count), || false)
                .unwrap(),
            &reference_window(&expected, count),
            "one-second history",
        );
    }
    assert_eq!(levels.cached_window(at_bucket_end(300)), Some(silence));
    assert_eq!(levels.completed_buckets(), 350);
}
