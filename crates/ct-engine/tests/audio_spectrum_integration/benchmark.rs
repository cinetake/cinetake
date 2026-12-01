//! Opt-in generated-media feasibility measurement, not native playback latency.

use std::time::Instant;

use ct_engine::audio_levels::{LevelError, MAX_CACHE_BYTES};

use super::*;

#[test]
#[ignore = "opt-in generated 600-second canonical spectrum retention benchmark"]
fn spectrum_history_reuses_canonical_pcm_with_separate_payload_budgets() {
    const SECONDS: usize = 600;
    const COUNT: usize = SECONDS * 100;
    // Ten clips reuse one generated minute; neither evaluator retains source PCM.
    let fixture = ToneFixture::new(60, false);
    let mut plain = fixture.project();
    let original = plain.timeline.tracks[0].clips[0].clone();
    for minute in 1..SECONDS / 60 {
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
        let mut expected_peak = None;
        for (mode, bytes) in [
            (PayloadMode::Peaks, 8),
            (PayloadMode::Waveform, 16),
            (PayloadMode::Spectrum, 144),
        ] {
            assert!(COUNT * bytes <= MAX_CACHE_BYTES);
            let mut levels = LevelEvaluator::with_config(
                project.clone(),
                AnalysisConfig {
                    mode,
                    max_buckets: COUNT,
                },
            )
            .unwrap();
            let start = Instant::now();
            let peak = levels.evaluate(at_bucket_end(COUNT), || false).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(levels.completed_buckets(), COUNT);
            assert!(peak.0.iter().all(|value| *value > 0.01));
            if let Some(expected) = expected_peak {
                assert_eq!(peak, expected, "all modes share actual mixed PCM");
            } else {
                expected_peak = Some(peak);
            }
            if mode == PayloadMode::Spectrum {
                let snapshot = levels.cached_spectrum(at_bucket_end(COUNT)).unwrap();
                assert!(
                    snapshot
                        .bands
                        .unwrap()
                        .0
                        .iter()
                        .flatten()
                        .any(|&code| code > 10_000)
                );
                assert_eq!(snapshot.window.last().unwrap().peak(), peak);
            }
            let revisit = Instant::now();
            for count in (0..COUNT).step_by(97).rev().map(|index| index + 1) {
                let at = at_bucket_end(count);
                match mode {
                    PayloadMode::Peaks => assert_eq!(
                        levels.evaluate(at, || false).unwrap(),
                        levels.cached(at).unwrap()
                    ),
                    PayloadMode::Waveform => assert_eq!(
                        levels.evaluate_window(at, || false).unwrap(),
                        levels.cached_window(at).unwrap()
                    ),
                    PayloadMode::Spectrum => assert_eq!(
                        levels.evaluate_spectrum(at, || false).unwrap(),
                        levels.cached_spectrum(at).unwrap()
                    ),
                }
            }
            let revisit_elapsed = revisit.elapsed();
            assert_eq!(levels.completed_buckets(), COUNT);
            assert!(matches!(
                levels.evaluate(at_bucket_end(COUNT + 1), || false),
                Err(LevelError::CacheLimit { .. })
            ));
            assert_eq!(levels.completed_buckets(), COUNT);
            eprintln!(
                "spectrum mix {name} {mode:?}: duration={SECONDS}s, elapsed={elapsed:?}, speed={:.2}x, buckets={COUNT}, logical_payload_bytes={}, revisit={revisit_elapsed:?}; no worker mirror or process-memory claim",
                SECONDS as f64 / elapsed.as_secs_f64(),
                COUNT * bytes
            );
        }
    }
}
