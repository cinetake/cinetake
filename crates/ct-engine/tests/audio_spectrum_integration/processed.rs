//! Canonical source-zero history, existing effects, speed and nested groups.
use std::cell::Cell;

use super::*;
use ct_engine::audio_levels::LevelError;
use ct_model::{
    Speed,
    audio::{Compressor, Normalize},
};

pub fn compressed(mut project: Project) -> Project {
    project.timeline.tracks[0].clips[0].audio.effects.compressor = Some(Compressor {
        threshold_db: -18.0,
        ratio: 10.0,
        attack_ms: 1.0,
        release_ms: 1800.0,
        makeup_db: 0.0,
        knee_db: 0.0,
    });
    project
}

#[test]
fn processed_spectra_match_independent_mixer_pulls_for_late_and_backward_requests() {
    let fixture = support::Fixture::new(2);
    let compressed = compressed(fixture.project());
    let mut sped = fixture.project();
    sped.timeline.tracks[0].clips[0].speed = Speed::from_factor(2.0);
    sped.timeline.tracks[0].clips[0].duration = Time::from_seconds(1.0);
    let mut nested = support::wrap(support::wrap(compressed.clone()));
    nested.timeline.tracks[0].volume = 0.5;
    nested.timeline.tracks[0].clips[0].audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
    for (name, project) in [
        ("compressor", compressed),
        ("speed", sped),
        ("nested normalized compressor", nested),
    ] {
        let project = Arc::new(project);
        let pcm = reference_pcm(project.clone(), 0, 200 * BUCKET, 137);
        let expected = oracle::expected(&pcm);
        let mut direct = evaluator(project.clone(), 200);
        let mut sequential = evaluator(project.clone(), 200);
        oracle::assert_snapshot(
            &direct
                .evaluate_spectrum(at_bucket_end(200), || false)
                .unwrap(),
            &expected[199],
            name,
        );
        for count in 1..=200 {
            oracle::assert_snapshot(
                &sequential
                    .evaluate_spectrum(at_bucket_end(count), || false)
                    .unwrap(),
                &expected[count - 1],
                name,
            );
        }
        let mut backwards = evaluator(project, 200);
        for count in [100, 17, 199, 80, 200, 4, 5, 113] {
            let at = at_bucket_end(count);
            oracle::assert_snapshot(
                &backwards.evaluate_spectrum(at, || false).unwrap(),
                &expected[count - 1],
                name,
            );
            assert_eq!(direct.cached_spectrum(at), sequential.cached_spectrum(at));
        }
        assert_eq!(backwards.completed_buckets(), 200);
    }
}

#[test]
fn late_compressor_spectrum_keeps_history_and_cancelled_prefix_requires_fresh_retry() {
    let fixture = support::Fixture::new(2);
    let project = Arc::new(compressed(fixture.project()));
    let pcm = reference_pcm(project.clone(), 0, 120 * BUCKET, 137);
    let expected = oracle::expected(&pcm);
    let mut fresh_window = vec![0.0; 352 * 2];
    fresh_window.extend(reference_pcm(
        project.clone(),
        100 * BUCKET - 2_048,
        2_048,
        137,
    ));
    let reset = oracle::expected(&fresh_window);
    let expected_band = expected[99].bands.unwrap().0[0][17];
    let reset_band = reset[4].bands.unwrap().0[0][17];
    assert!(
        expected_band.abs_diff(reset_band) > 100,
        "fixture must distinguish fresh-seek compression from canonical history"
    );

    let mut levels = evaluator(project.clone(), 120);
    oracle::assert_snapshot(
        &levels
            .evaluate_spectrum(at_bucket_end(100), || false)
            .unwrap(),
        &expected[99],
        "first late request",
    );
    let warm = levels.cached_spectrum(at_bucket_end(80)).unwrap();
    let calls = Cell::new(0);
    let result = levels.evaluate_spectrum(at_bucket_end(120), || {
        calls.set(calls.get() + 1);
        calls.get() >= 32
    });
    assert_eq!(result, Err(LevelError::Interrupted));
    let committed = levels.completed_buckets();
    assert!((100..120).contains(&committed));
    assert_eq!(levels.cached_spectrum(at_bucket_end(80)), Some(warm));
    assert!(
        levels
            .cached_spectrum(at_bucket_end(committed + 1))
            .is_none()
    );
    assert_eq!(
        levels.evaluate_spectrum(at_bucket_end(80), || false),
        Err(LevelError::Interrupted)
    );
    let mut retry = evaluator(project, 120);
    oracle::assert_snapshot(
        &retry
            .evaluate_spectrum(at_bucket_end(120), || false)
            .unwrap(),
        &expected[119],
        "fresh owner retry",
    );
}
