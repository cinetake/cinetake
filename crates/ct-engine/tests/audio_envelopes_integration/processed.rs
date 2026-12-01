//! Stateful processing must use the canonical prefix for signed values as well.

use std::cell::Cell;

use ct_engine::audio_levels::LevelError;
use ct_model::audio::{Compressor, Normalize};

use super::*;
use support::{Fixture, wrap};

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
fn signed_windows_match_independent_dsp_history_for_direct_sequential_and_backward_requests() {
    let fixture = Fixture::new(2);
    let compressed = compressed(fixture.project());
    let mut nested = wrap(wrap(compressed.clone()));
    nested.timeline.tracks[0].clips[0].audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
    nested.timeline.tracks[0].volume = 0.5;
    for (name, project) in [("compressor", compressed), ("nested normalization", nested)] {
        let project = Arc::new(project);
        let expected = envelopes(&reference_pcm(project.clone(), 0, 200 * BUCKET, 137));
        let reset = envelopes(&reference_pcm(project.clone(), 99 * BUCKET, BUCKET, 137))[0];
        assert!(
            (expected[99].max[0] - reset.max[0]).abs() > 0.005,
            "{name} must distinguish fresh-seek DSP state from the canonical prefix"
        );
        let mut direct = evaluator(project.clone(), 200);
        let mut sequential = evaluator(project.clone(), 200);
        assert_window(
            &direct
                .evaluate_window(at_bucket_end(200), || false)
                .unwrap(),
            &reference_window(&expected, 200),
            name,
        );
        for count in 1..=200 {
            assert_window(
                &sequential
                    .evaluate_window(at_bucket_end(count), || false)
                    .unwrap(),
                &reference_window(&expected, count),
                name,
            );
        }
        let mut mixed_requests = evaluator(project, 200);
        for count in [1, 13, 2, 49, 113, 80, 200, 17, 199] {
            let expected_window = reference_window(&expected, count);
            let at = at_bucket_end(count);
            assert_window(
                &mixed_requests.evaluate_window(at, || false).unwrap(),
                &expected_window,
                name,
            );
            assert_window(&direct.cached_window(at).unwrap(), &expected_window, name);
            assert_window(
                &sequential.cached_window(at).unwrap(),
                &expected_window,
                name,
            );
        }
        assert_eq!(mixed_requests.completed_buckets(), 200);
        assert_eq!(direct.completed_buckets(), 200);
        assert_eq!(sequential.completed_buckets(), 200);
    }
}

#[test]
fn cancelled_signed_evaluation_preserves_complete_history_and_requires_fresh_retry() {
    let fixture = Fixture::new(2);
    let project = Arc::new(compressed(fixture.project()));
    let mut interrupted = evaluator(project.clone(), 200);
    let warm = interrupted
        .evaluate_window(at_bucket_end(80), || false)
        .unwrap();
    let calls = Cell::new(0);
    let result = interrupted.evaluate_window(at_bucket_end(120), || {
        calls.set(calls.get() + 1);
        calls.get() >= 32
    });
    assert_eq!(result, Err(LevelError::Interrupted));
    let committed = interrupted.completed_buckets();
    assert!((80..120).contains(&committed));
    assert_eq!(interrupted.cached_window(at_bucket_end(80)), Some(warm));
    assert!(
        interrupted
            .cached_window(at_bucket_end(committed + 1))
            .is_none()
    );
    for count in [80, 120] {
        assert_eq!(
            interrupted.evaluate_window(at_bucket_end(count), || false),
            Err(LevelError::Interrupted)
        );
    }
    assert_eq!(interrupted.completed_buckets(), committed);
    let expected = envelopes(&reference_pcm(project.clone(), 0, 120 * BUCKET, 137));
    let mut retry = evaluator(project, 200);
    assert_window(
        &retry.evaluate_window(at_bucket_end(120), || false).unwrap(),
        &reference_window(&expected, 120),
        "fresh signed retry",
    );
}
