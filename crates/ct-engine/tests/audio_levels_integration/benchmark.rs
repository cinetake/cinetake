//! Opt-in evaluator feasibility measurement. No audio device or user media.

use std::sync::Arc;
use std::time::Instant;

use ct_engine::audio_levels::{LevelError, LevelEvaluator, StereoPeak};
use ct_model::Time;
use ct_model::audio::Compressor;

use super::support::{Fixture, at_bucket_end};

#[test]
#[ignore = "opt-in generated long-timeline feasibility benchmark"]
fn long_timeline_levels_retain_compact_buckets_and_honor_the_budget() {
    let seconds = std::env::var("CT_LEVEL_BENCH_SECONDS")
        .ok()
        .map(|s| s.parse::<usize>().expect("integer seconds"))
        .unwrap_or(600);
    assert!((60..=3600).contains(&seconds) && seconds.is_multiple_of(60));
    // Generate in small writes: the benchmark never holds its whole source PCM.
    let fixture = Fixture::new(60);
    let mut project = fixture.project();
    let original = project.timeline.tracks[0].clips[0].clone();
    for minute in 1..seconds / 60 {
        let mut clip = original.clone();
        clip.start = Time::from_seconds((minute * 60) as f64);
        project.timeline.insert_clip(0, clip).unwrap();
    }
    let mut compressed = project.clone();
    for clip in &mut compressed.timeline.tracks[0].clips {
        clip.audio.effects.compressor = Some(Compressor {
            threshold_db: -18.0,
            ratio: 10.0,
            attack_ms: 1.0,
            release_ms: 1800.0,
            makeup_db: 0.0,
            knee_db: 0.0,
        });
    }
    for (name, project) in [("plain", project), ("compressor", compressed)] {
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        let target = seconds * 100;
        let mut evaluator = LevelEvaluator::new(Arc::new(project), target).unwrap();
        let start = Instant::now();
        let peak = evaluator.evaluate(at_bucket_end(target), || false).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(evaluator.completed_buckets(), target);
        assert!(peak.0.iter().any(|amplitude| *amplitude > 0.01));
        let revisit = Instant::now();
        for count in (0..target).step_by(97).rev().map(|index| index + 1) {
            assert_eq!(
                evaluator.evaluate(at_bucket_end(count), || false).unwrap(),
                evaluator.cached(at_bucket_end(count)).unwrap()
            );
        }
        let revisit_elapsed = revisit.elapsed();
        assert_eq!(evaluator.completed_buckets(), target);
        assert!(matches!(
            evaluator.evaluate(at_bucket_end(target + 1), || false),
            Err(LevelError::CacheLimit { .. })
        ));
        assert_eq!(evaluator.completed_buckets(), target);
        eprintln!(
            "level benchmark {name}: duration={seconds}s, elapsed={elapsed:?}, speed={:.2}x, buckets={target}, logical_peak_bytes={}, revisit={revisit_elapsed:?}",
            seconds as f64 / elapsed.as_secs_f64(),
            target * std::mem::size_of::<StereoPeak>()
        );
    }
}
