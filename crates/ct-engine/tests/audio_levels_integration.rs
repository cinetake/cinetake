//! The canonical level evaluator observes real mixed generated stereo, not devices.

use std::cell::Cell;
use std::sync::Arc;

use ct_engine::audio_levels::{LevelError, LevelEvaluator};
use ct_model::audio::{Compressor, Limiter, Normalize};
use ct_model::{Project, Speed, Time};

#[path = "audio_levels_integration/benchmark.rs"]
mod benchmark;
#[path = "audio_levels_integration/support.rs"]
mod support;
use support::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm, wrap};

fn evaluator(project: Project) -> LevelEvaluator {
    LevelEvaluator::new(Arc::new(project), 300).unwrap()
}

fn compressed(mut project: Project) -> Project {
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
fn generated_stereo_gain_mute_and_master_limit_have_independent_sentinels() {
    let fixture = Fixture::new(2);
    let plain = fixture.project();
    let sample = Time::from_millis(100);
    let mut direct = evaluator(plain.clone());
    near(
        direct.evaluate(sample, || false).unwrap().0,
        [0.125, 0.03125],
        "dry",
    );

    let mut quieter = plain.clone();
    quieter.timeline.tracks[0].volume = 0.5;
    quieter.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    near(
        evaluator(quieter).evaluate(sample, || false).unwrap().0,
        [0.03125, 0.0078125],
        "clip and track gain",
    );

    let mut muted = plain.clone();
    muted.timeline.tracks[0].muted = true;
    assert_eq!(
        evaluator(muted).evaluate(sample, || false).unwrap().0,
        [0.0; 2]
    );

    let mut overloaded = plain;
    overloaded.timeline.tracks[0].volume = 4.0;
    overloaded.timeline.tracks[0].clips[0].audio.volume.value = 4.0;
    near(
        evaluator(overloaded).evaluate(sample, || false).unwrap().0,
        [1.0, 0.25],
        "linked stereo master limit",
    );
}

#[test]
fn processed_mix_matches_independent_chunking_and_backwards_requests() {
    let fixture = Fixture::new(2);
    let plain = fixture.project();
    let mut faded = plain.clone();
    faded.timeline.tracks[0].volume = 0.5;
    faded.timeline.tracks[0].clips[0].audio.fade_in = Time::from_millis(400);
    faded.timeline.tracks[0].clips[0].audio.fade_out = Time::from_millis(300);
    let mut limited = plain.clone();
    limited.timeline.tracks[0].clips[0].audio.effects.limiter = Some(Limiter {
        ceiling_db: -12.0,
        release_ms: 700.0,
    });
    let mut normalized = plain.clone();
    normalized.timeline.tracks[0].clips[0]
        .audio
        .effects
        .normalize = Some(Normalize { peak_db: -6.0 });
    let mut sped = plain.clone();
    sped.timeline.tracks[0].clips[0].speed = Speed::from_factor(2.0);
    sped.timeline.tracks[0].clips[0].duration = Time::from_seconds(1.0);
    let mut nested = wrap(wrap(compressed(plain.clone())));
    nested.timeline.tracks[0].volume = 0.5;
    nested.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let unprocessed = peaks(&reference_pcm(
        Arc::new(plain.clone()),
        0,
        2 * RATE as usize,
        137,
    ));

    for (name, project) in [
        ("fade and gain", faded),
        ("compressor", compressed(plain)),
        ("clip limiter", limited),
        ("normalization", normalized),
        ("speed", sped),
        ("nested controls", nested),
    ] {
        let project = Arc::new(project);
        let expected = peaks(&reference_pcm(project.clone(), 0, 2 * RATE as usize, 137));
        assert!(
            expected
                .iter()
                .zip(&unprocessed)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.01 || (a[1] - b[1]).abs() > 0.01),
            "{name} fixture did not exercise its processing control"
        );
        let mut whole = LevelEvaluator::new(project.clone(), 300).unwrap();
        whole.evaluate(at_bucket_end(200), || false).unwrap();
        let mut requested = LevelEvaluator::new(project, 300).unwrap();
        for count in [1, 13, 2, 49, 113, 80, 200, 17, 199] {
            near(
                requested
                    .evaluate(at_bucket_end(count), || false)
                    .unwrap()
                    .0,
                expected[count - 1],
                name,
            );
        }
        assert_eq!(whole.completed_buckets(), 200);
        assert_eq!(requested.completed_buckets(), 200);
        for (index, peak) in expected.into_iter().enumerate() {
            let time = at_bucket_end(index + 1);
            near(whole.cached(time).unwrap().0, peak, name);
            near(requested.cached(time).unwrap().0, peak, name);
        }
    }
}

#[test]
fn first_late_request_keeps_compressor_release_from_composition_zero() {
    let fixture = Fixture::new(2);
    let project = Arc::new(compressed(fixture.project()));
    let from_zero = peaks(&reference_pcm(project.clone(), 0, 100 * BUCKET, 137));
    let fresh_seek = peaks(&reference_pcm(project.clone(), 99 * BUCKET, BUCKET, 137))[0];
    let expected = from_zero[99];
    assert!(
        (fresh_seek[0] - expected[0]).abs() > 0.01,
        "control must distinguish lost compressor history: {fresh_seek:?}, {expected:?}"
    );
    let mut levels = LevelEvaluator::new(project, 300).unwrap();
    near(
        levels.evaluate(at_bucket_end(100), || false).unwrap().0,
        expected,
        "first late seek",
    );
}

#[test]
fn interruption_keeps_only_complete_cached_results_and_new_owner_replays_history() {
    let fixture = Fixture::new(2);
    let project = Arc::new(compressed(fixture.project()));
    let mut interrupted = LevelEvaluator::new(project.clone(), 300).unwrap();
    let warm = interrupted.evaluate(at_bucket_end(80), || false).unwrap();
    let calls = Cell::new(0);
    let result = interrupted.evaluate(at_bucket_end(120), || {
        calls.set(calls.get() + 1);
        calls.get() >= 32
    });
    assert_eq!(result, Err(LevelError::Interrupted));
    assert!(interrupted.is_interrupted());
    assert!(calls.get() >= 32);
    let complete = interrupted.completed_buckets();
    assert!((80..120).contains(&complete));
    assert_eq!(interrupted.cached(at_bucket_end(80)), Some(warm));
    assert!(interrupted.cached(at_bucket_end(complete + 1)).is_none());
    assert_eq!(
        interrupted.evaluate(at_bucket_end(80), || false),
        Err(LevelError::Interrupted)
    );
    assert_eq!(
        interrupted.evaluate(at_bucket_end(120), || false),
        Err(LevelError::Interrupted)
    );
    assert_eq!(interrupted.completed_buckets(), complete);

    let expected = peaks(&reference_pcm(project.clone(), 0, 120 * BUCKET, 137))[119];
    let mut retry = LevelEvaluator::new(project, 300).unwrap();
    near(
        retry.evaluate(at_bucket_end(120), || false).unwrap().0,
        expected,
        "fresh owner retry",
    );
}
