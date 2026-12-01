//! Actual generated-source publications, mode replacements and cached prefixes.
use super::*;
use ct_engine::audio_levels::worker::{SpectrumLookup, WorkerError};
use ct_engine::audio_levels::{LevelError, MAX_SPECTRUM_BUCKETS};

#[path = "driver.rs"]
mod driver;
use driver::Running;

#[test]
fn actual_worker_keeps_one_coherent_spectrum_window_across_prefetch_and_replacement() {
    let fixture = ToneFixture::new(2, false);
    let project = Arc::new(fixture.project());
    let expected = oracle::expected(&reference_pcm(project.clone(), 0, 160 * BUCKET, 137));
    let running = Running::new(project.clone(), config(160));
    assert_eq!(running.spectrum(Time::ZERO).bands, None);
    running.worker().request(at_bucket_end(10), 110).unwrap();
    oracle::assert_snapshot(
        &running.spectrum(at_bucket_end(120)),
        &expected[119],
        "prefetched horizon",
    );
    for count in [1, 4, 5, 10, 80, 100, 101, 120, 17] {
        oracle::assert_snapshot(
            &running.spectrum(at_bucket_end(count)),
            &expected[count - 1],
            "backward publication",
        );
    }
    assert!(matches!(
        running
            .worker()
            .replace_with_config(project.clone(), config(MAX_SPECTRUM_BUCKETS + 1)),
        Err(WorkerError::Level(LevelError::InvalidBudget))
    ));
    oracle::assert_snapshot(
        &running.spectrum(at_bucket_end(120)),
        &expected[119],
        "invalid replacement retained generation",
    );

    let mut changed = (*project).clone();
    changed.timeline.tracks[0].volume = 0.25;
    changed.settings.frame_rate = FrameRate::FPS_59_94;
    let changed = Arc::new(changed);
    let changed_expected = oracle::expected(&reference_pcm(changed.clone(), 0, 160 * BUCKET, 137));
    assert_ne!(changed_expected[119].bands, expected[119].bands);
    running
        .worker()
        .replace_with_config(changed, config(160))
        .unwrap();
    match running.worker().lookup_spectrum(at_bucket_end(120)) {
        SpectrumLookup::Pending => {}
        SpectrumLookup::Ready(snapshot) => oracle::assert_snapshot(
            &snapshot,
            &changed_expected[119],
            "immediate new generation",
        ),
        other => panic!("replacement failed: {other:?}"),
    }
    running.worker().request(at_bucket_end(10), 110).unwrap();
    oracle::assert_snapshot(
        &running.spectrum(at_bucket_end(120)),
        &changed_expected[119],
        "replaced signal and envelope together",
    );
    assert_eq!(
        running.spectrum(at_bucket_end(4)).bands,
        None,
        "future prefetch cannot fill warm-up"
    );

    for mode in [PayloadMode::Peaks, PayloadMode::Waveform] {
        running
            .worker()
            .replace_with_config(
                project.clone(),
                AnalysisConfig {
                    mode,
                    max_buckets: 80,
                },
            )
            .unwrap();
        assert!(matches!(
            running.status(Time::ZERO),
            SpectrumLookup::Failed(WorkerError::Level(LevelError::SpectrumUnavailable))
        ));
    }
    running
        .worker()
        .replace_with_config(project, config(80))
        .unwrap();
    running
        .worker()
        .request(at_bucket_end(5), usize::MAX)
        .unwrap();
    oracle::assert_snapshot(
        &running.spectrum(at_bucket_end(80)),
        &expected[79],
        "spectrum mode restored",
    );
    assert!(matches!(
        running.worker().request(at_bucket_end(81), 0),
        Err(WorkerError::Level(LevelError::CacheLimit {
            requested: 81,
            limit: 80
        }))
    ));
    running.finish();
}
