//! Opt-in long-prefix measurements; payload bytes are not process RSS.

use std::time::Instant;

use ct_engine::audio_levels::{
    LevelError, MAX_BUCKETS, MAX_CACHE_BYTES, MAX_ENVELOPE_BUCKETS, StereoPeak,
};

use super::*;
use support::Fixture;

#[test]
#[ignore = "opt-in generated envelope long-prefix feasibility benchmark"]
fn long_signed_history_and_legacy_peaks_keep_separate_payload_budgets() {
    let seconds = std::env::var("CT_ENVELOPE_BENCH_SECONDS")
        .ok()
        .map(|value| value.parse::<usize>().expect("integer seconds"))
        .unwrap_or(600);
    assert!((60..=3600).contains(&seconds) && seconds.is_multiple_of(60));
    assert_eq!(std::mem::size_of::<StereoPeak>(), 8);
    assert_eq!(std::mem::size_of::<StereoEnvelope>(), 16);
    assert_eq!(
        MAX_BUCKETS * std::mem::size_of::<StereoPeak>(),
        MAX_CACHE_BYTES
    );
    assert_eq!(
        MAX_ENVELOPE_BUCKETS * std::mem::size_of::<StereoEnvelope>(),
        MAX_CACHE_BYTES
    );
    // One generated minute is reused by adjacent clips; no full-timeline PCM
    // vector is generated or retained by this measurement.
    let fixture = Fixture::new(60);
    let mut plain = fixture.project();
    let original = plain.timeline.tracks[0].clips[0].clone();
    for minute in 1..seconds / 60 {
        let mut clip = original.clone();
        clip.start = Time::from_seconds((minute * 60) as f64);
        plain.timeline.insert_clip(0, clip).unwrap();
    }
    let mut compressed = plain.clone();
    let compressor = processed::compressed(fixture.project()).timeline.tracks[0].clips[0]
        .audio
        .effects
        .compressor;
    for clip in &mut compressed.timeline.tracks[0].clips {
        clip.audio.effects.compressor = compressor;
    }
    for (name, project) in [("plain", plain), ("compressor", compressed)] {
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        let project = Arc::new(project);
        let target = seconds * 100;
        for mode in [PayloadMode::Peaks, PayloadMode::Waveform] {
            let mut levels = LevelEvaluator::with_config(
                project.clone(),
                AnalysisConfig {
                    mode,
                    max_buckets: target,
                },
            )
            .unwrap();
            let start = Instant::now();
            match mode {
                PayloadMode::Peaks => {
                    levels.evaluate(at_bucket_end(target), || false).unwrap();
                }
                PayloadMode::Waveform => {
                    let window = levels
                        .evaluate_window(at_bucket_end(target), || false)
                        .unwrap();
                    assert!(
                        window
                            .iter()
                            .any(|value| value.min[0] < -0.01 && value.max[0] > 0.01)
                    );
                }
                PayloadMode::Spectrum => unreachable!("separate spectrum benchmark"),
            }
            let elapsed = start.elapsed();
            assert_eq!(levels.completed_buckets(), target);
            assert!(levels.cached(at_bucket_end(target)).unwrap().0[0] > 0.01);
            let revisit = Instant::now();
            for count in (0..target).step_by(97).rev().map(|index| index + 1) {
                match mode {
                    PayloadMode::Peaks => assert_eq!(
                        levels.evaluate(at_bucket_end(count), || false).unwrap(),
                        levels.cached(at_bucket_end(count)).unwrap()
                    ),
                    PayloadMode::Waveform => assert_eq!(
                        levels
                            .evaluate_window(at_bucket_end(count), || false)
                            .unwrap(),
                        levels.cached_window(at_bucket_end(count)).unwrap()
                    ),
                    PayloadMode::Spectrum => unreachable!("separate spectrum benchmark"),
                }
            }
            let revisit_elapsed = revisit.elapsed();
            assert_eq!(levels.completed_buckets(), target);
            assert!(matches!(
                levels.evaluate(at_bucket_end(target + 1), || false),
                Err(LevelError::CacheLimit { .. })
            ));
            assert_eq!(levels.completed_buckets(), target);
            let payload_size = match mode {
                PayloadMode::Peaks => 8,
                PayloadMode::Waveform => 16,
                PayloadMode::Spectrum => unreachable!("separate spectrum benchmark"),
            };
            eprintln!(
                "envelope benchmark {name} {mode:?}: duration={seconds}s, elapsed={elapsed:?}, speed={:.2}x, buckets={target}, logical_payload_bytes={}, window_slots={WINDOW_BUCKETS}, revisit={revisit_elapsed:?}",
                seconds as f64 / elapsed.as_secs_f64(),
                target * payload_size
            );
        }
    }
}
