//! Actual worker publications must contain one complete signed generation.

use ct_engine::audio_levels::worker::{EnvelopeLookup, WorkerError};
use ct_engine::audio_levels::{LevelError, MAX_ENVELOPE_BUCKETS};

use super::*;
use driver::Running;

#[test]
fn public_signed_worker_prefetches_history_and_replaces_mode_budget_and_signal_atomically() {
    let fixture = SignedFixture::new();
    let project = Arc::new(fixture.project());
    let pcm = reference_pcm(project.clone(), 0, 160 * BUCKET, 137);
    let expected = envelopes(&pcm);
    let expected_peaks = peaks(&pcm);
    let running = Running::new(project.clone(), config(160));
    assert_eq!(
        running.window(Time::ZERO),
        [StereoEnvelope::default(); WINDOW_BUCKETS]
    );
    // Wait at the prefetched horizon without requesting it, then revisit several
    // complete windows without resetting the canonical worker prefix.
    running.worker().request(at_bucket_end(10), 110).unwrap();
    assert_window(
        &running.window(at_bucket_end(120)),
        &reference_window(&expected, 120),
        "prefetched signed history",
    );
    for count in [10, 80, 100, 13, 119] {
        assert_window(
            &running.window(at_bucket_end(count)),
            &reference_window(&expected, count),
            "backward signed lookup",
        );
        support::near(
            running.peak(at_bucket_end(count)).0,
            expected_peaks[count - 1],
            "derived async bars",
        );
    }
    assert!(matches!(
        running
            .worker()
            .replace_with_config(project.clone(), config(MAX_ENVELOPE_BUCKETS + 1)),
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    assert_window(
        &running.window(at_bucket_end(120)),
        &reference_window(&expected, 120),
        "invalid replacement preserves generation",
    );

    let mut quiet = (*project).clone();
    quiet.timeline.tracks[0].volume = 0.25;
    let quiet = Arc::new(quiet);
    let quiet_pcm = reference_pcm(quiet.clone(), 0, 160 * BUCKET, 137);
    let quiet_reference = envelopes(&quiet_pcm);
    let quiet_peaks = peaks(&quiet_pcm);
    running
        .worker()
        .replace_with_config(quiet.clone(), config(160))
        .unwrap();
    match running.worker().lookup_window(at_bucket_end(120)) {
        EnvelopeLookup::Pending => {}
        EnvelopeLookup::Ready(window) => assert_window(
            &window,
            &reference_window(&quiet_reference, 120),
            "immediate new generation",
        ),
        EnvelopeLookup::Failed(error) => panic!("signed replacement failed: {error:?}"),
    }
    running.worker().request(at_bucket_end(10), 110).unwrap();
    assert_window(
        &running.window(at_bucket_end(120)),
        &reference_window(&quiet_reference, 120),
        "new signal in every window slot",
    );

    let peak_config = AnalysisConfig {
        mode: PayloadMode::Peaks,
        max_buckets: 80,
    };
    running
        .worker()
        .replace_with_config(project.clone(), peak_config)
        .unwrap();
    assert!(matches!(
        running.window_status(Time::ZERO),
        EnvelopeLookup::Failed(WorkerError::Level(LevelError::WaveformUnavailable))
    ));
    running
        .worker()
        .request(at_bucket_end(10), usize::MAX)
        .unwrap();
    support::near(
        running.peak(at_bucket_end(80)).0,
        expected_peaks[79],
        "replacement peak mode",
    );
    // The old convenience replacement must preserve the selected mode and budget.
    running.worker().replace(quiet).unwrap();
    running
        .worker()
        .request(at_bucket_end(10), usize::MAX)
        .unwrap();
    support::near(
        running.peak(at_bucket_end(80)).0,
        quiet_peaks[79],
        "legacy replace keeps config",
    );
    assert!(matches!(
        running.window_status(Time::ZERO),
        EnvelopeLookup::Failed(WorkerError::Level(LevelError::WaveformUnavailable))
    ));
    assert!(matches!(
        running.worker().request(at_bucket_end(81), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 81,
            limit: 80
        }))
    ));
    running.finish();
}
