use super::*;
use crate::audio_levels::{MAX_CACHE_BYTES, MAX_ENVELOPE_BUCKETS};

#[test]
fn mode_caps_preserve_the_existing_peak_budget_without_payload_allocation() {
    assert_eq!(std::mem::size_of::<StereoPeak>(), 8);
    assert_eq!(std::mem::size_of::<StereoEnvelope>(), 16);
    assert_eq!(MAX_BUCKETS, MAX_CACHE_BYTES / 8);
    assert_eq!(MAX_ENVELOPE_BUCKETS, MAX_CACHE_BYTES / 16);
    assert_eq!(
        AnalysisConfig::default(),
        AnalysisConfig {
            mode: PayloadMode::Peaks,
            max_buckets: MAX_BUCKETS
        }
    );
    for mode in [PayloadMode::Peaks, PayloadMode::Waveform] {
        let limit = mode.max_buckets();
        for invalid in [limit + 1, usize::MAX] {
            assert!(matches!(
                Cache::with_config(AnalysisConfig {
                    mode,
                    max_buckets: invalid
                }),
                Err(LevelError::InvalidBudget)
            ));
        }
        let mut cache = Cache::with_config(AnalysisConfig {
            mode,
            max_buckets: limit,
        })
        .unwrap();
        assert_eq!(cache.buckets.capacity(), 0);
        assert!(
            matches!(cache.evaluate(Time::MAX, &|| panic!("oversized requests fail before polling or render"), |_, _, _| panic!("no render")), Err(LevelError::CacheLimit { requested, limit: actual }) if requested > limit as u64 && actual == limit)
        );
        assert_eq!(cache.buckets.capacity(), 0);
        assert_eq!(cache.completed_buckets(), 0);
    }
    assert!(
        matches!(
            Cache::with_config(AnalysisConfig {
                mode: PayloadMode::Waveform,
                max_buckets: MAX_BUCKETS
            }),
            Err(LevelError::InvalidBudget)
        ),
        "do not silently clamp the peak capacity into waveform mode"
    );
}

#[test]
fn zero_waveform_budget_has_known_pre_origin_silence_but_no_complete_bucket() {
    let mut cache = waveform(0);
    for at in [Time(i64::MIN), Time::ZERO, time(1) - Time(1)] {
        assert_eq!(
            cache.evaluate_window(at, &|| false, |_, _, _| panic!("no samples needed")),
            Ok([StereoEnvelope::default(); WINDOW_BUCKETS])
        );
        assert_eq!(cache.cached_envelope(at), Some(StereoEnvelope::default()));
    }
    assert_eq!(
        cache.evaluate_window(time(1), &|| false, |_, _, _| panic!(
            "zero-budget rejection"
        )),
        Err(LevelError::CacheLimit {
            requested: 1,
            limit: 0
        })
    );
    assert_eq!(cache.buckets.capacity(), 0);
    assert_eq!(cache.cached_window(time(1)), None);
    assert!(!cache.is_interrupted());
}

#[test]
fn waveform_growth_and_limit_errors_preserve_completed_history() {
    let mut cache = waveform(33);
    let window = cache
        .evaluate_window(time(33), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        })
        .unwrap();
    assert!(cache.buckets.capacity() <= 33);
    assert!(cache.buckets.capacity() * std::mem::size_of::<StereoEnvelope>() <= 33 * 16);
    assert_eq!(
        cache.evaluate_window(time(34), &|| false, |_, _, _| panic!(
            "out-of-budget request cannot mix"
        )),
        Err(LevelError::CacheLimit {
            requested: 34,
            limit: 33
        })
    );
    assert_eq!(
        cache.evaluate_window(time(33), &|| false, |_, _, _| panic!(
            "completed prefix retained"
        )),
        Ok(window)
    );
    assert_eq!(window[99], expected(32));
    assert!(!cache.is_interrupted());
}
