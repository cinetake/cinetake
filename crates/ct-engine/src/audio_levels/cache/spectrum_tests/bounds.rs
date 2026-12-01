use super::*;

#[test]
fn opt_in_payload_preserves_legacy_caps_and_uses_one_144_byte_record() {
    assert_eq!(std::mem::size_of::<StereoPeak>(), 8);
    assert_eq!(std::mem::size_of::<StereoEnvelope>(), 16);
    assert_eq!(std::mem::size_of::<SpectrumBucket>(), 144);
    assert_eq!(MAX_BUCKETS, MAX_CACHE_BYTES / 8);
    assert_eq!(MAX_ENVELOPE_BUCKETS, MAX_CACHE_BYTES / 16);
    assert_eq!(MAX_SPECTRUM_BUCKETS, MAX_CACHE_BYTES / 144);
    assert_eq!(AnalysisConfig::default().mode, PayloadMode::Peaks);
    assert!(!PayloadMode::Peaks.supports_waveform());
    assert!(PayloadMode::Waveform.supports_waveform());
    assert!(PayloadMode::Spectrum.supports_waveform());
    assert_eq!(FIRST_SPECTRUM_BUCKET, 5);
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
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
        let cache = Cache::with_config(AnalysisConfig {
            mode,
            max_buckets: limit,
        })
        .unwrap();
        assert_eq!(cache.buckets.capacity(), 0);
        assert_eq!(
            matches!(cache.buckets, Buckets::Spectrum { .. }),
            mode == PayloadMode::Spectrum
        );
    }
    assert!(matches!(
        Cache::with_config(AnalysisConfig {
            mode: PayloadMode::Spectrum,
            max_buckets: MAX_ENVELOPE_BUCKETS
        }),
        Err(LevelError::InvalidBudget)
    ));
}

#[test]
fn zero_budget_keeps_known_startup_but_never_admits_a_mixed_bucket() {
    let mut cache = spectrum(0);
    let before = cache
        .evaluate_spectrum(Time::ZERO, &|| false, |_, _, _| panic!("no render"))
        .unwrap();
    assert_eq!(before.bands, None);
    assert_eq!(before.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
    assert_eq!(
        cache.evaluate_spectrum(
            time(1),
            &|| panic!("budget before cancellation poll"),
            |_, _, _| panic!("no render")
        ),
        Err(LevelError::CacheLimit {
            requested: 1,
            limit: 0
        })
    );
    assert_eq!(cache.cached_spectrum(time(1)), None);
    assert_eq!(cache.buckets.capacity(), 0);
    assert_eq!(fft_position(&cache), 0);
    assert!(!cache.is_interrupted());
}

#[test]
fn budgets_reject_before_mix_or_fft_and_keep_the_entire_completed_prefix() {
    let mut cache = spectrum(33);
    let value = cache.evaluate_spectrum(time(33), &|| false, tone).unwrap();
    assert!(cache.buckets.capacity() <= 33);
    assert!(cache.buckets.capacity() * std::mem::size_of::<SpectrumBucket>() <= 33 * 144);
    assert_eq!(fft_position(&cache), 33 * 480);
    for at in [time(34), Time::MAX] {
        assert!(matches!(
            cache.evaluate_spectrum(at, &|| panic!("over budget before poll"), |_, _, _| panic!(
                "no render"
            )),
            Err(LevelError::CacheLimit { .. })
        ));
        assert_eq!(cache.cached_spectrum(time(33)), Some(value));
        assert_eq!(fft_position(&cache), 33 * 480);
    }
    assert_eq!(
        cache.evaluate_spectrum(time(33), &|| false, |_, _, _| panic!("reuse prefix")),
        Ok(value)
    );
    assert!(!cache.is_interrupted());
}

fn fft_position(cache: &Cache) -> u64 {
    match &cache.buckets {
        Buckets::Spectrum { analyzer, .. } => analyzer.position(),
        _ => panic!("expected opt-in FFT"),
    }
}
