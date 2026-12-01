//! Canonical cache/DSP boundary, using generated PCM and independent visual codes.

use std::cell::{Cell, RefCell};

use super::*;
use crate::audio_levels::{
    MAX_CACHE_BYTES, MAX_ENVELOPE_BUCKETS, MAX_SPECTRUM_BUCKETS, SpectrumBands,
};

mod bounds;
mod failure;

fn time(count: i64) -> Time {
    Time::from_samples(count * BUCKET_FRAMES as i64, SAMPLE_RATE)
}

fn spectrum(limit: usize) -> Cache {
    Cache::with_config(AnalysisConfig {
        mode: PayloadMode::Spectrum,
        max_buckets: limit,
    })
    .unwrap()
}

fn dc(_: Time, output: &mut [f32], _: &dyn Fn() -> bool) -> Result<(), LevelError> {
    for frame in output.as_chunks_mut::<2>().0 {
        frame.copy_from_slice(&[1.0, -1.0]);
    }
    Ok(())
}

fn tone(position: Time, output: &mut [f32], _: &dyn Fn() -> bool) -> Result<(), LevelError> {
    let start = position.to_samples(SAMPLE_RATE);
    for (index, frame) in output.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let phase = std::f64::consts::TAU * 37.0 * (start + index as i64) as f64 / 2048.0;
        let value = phase.sin() as f32 * 0.5;
        frame.copy_from_slice(&[value, -value]);
    }
    Ok(())
}

#[test]
fn known_startup_is_distinct_from_uncomputed_or_measured_silence() {
    let mut cache = spectrum(6);
    for at in [Time(i64::MIN), Time::ZERO, time(1) - Time(1)] {
        let value = cache
            .evaluate_spectrum(at, &|| false, |_, _, _| panic!("no complete bucket"))
            .unwrap();
        assert_eq!(value.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
        assert_eq!(value.bands, None);
    }
    assert_eq!(cache.cached_spectrum(time(1)), None);
    let four = cache.evaluate_spectrum(time(4), &|| false, dc).unwrap();
    assert_eq!(four.bands, None);
    assert_eq!(
        four.window[99],
        StereoEnvelope {
            min: [1.0, -1.0],
            max: [1.0, -1.0]
        }
    );
    assert_eq!(
        cache.cached_spectrum_bucket(time(4)).unwrap().bands,
        SpectrumBands::default()
    );
    assert_eq!(cache.cached_spectrum(time(5)), None);
    assert_eq!(cache.cached_spectrum(time(5) - Time(1)), Some(four));
    let first = cache.evaluate_spectrum(time(5), &|| false, dc).unwrap();
    let bands = first.bands.unwrap();
    assert_eq!(bands.0[0][0], 52_428);
    assert_eq!(bands.0[1][0], 52_428);
    assert_eq!(
        cache.cached_spectrum(time(4)).unwrap().bands,
        None,
        "precomputed FFT cannot leak into startup"
    );
    let mut silent = spectrum(5);
    let measured = silent
        .evaluate_spectrum(time(5), &|| false, |_, _, _| Ok(()))
        .unwrap();
    assert_eq!(measured.bands, Some(SpectrumBands::default()));
}

#[test]
fn spectrum_mode_keeps_signed_envelopes_peaks_and_independent_stereo_tones() {
    let mut cache = spectrum(12);
    let value = cache.evaluate_spectrum(time(12), &|| false, tone).unwrap();
    let bands = value.bands.unwrap();
    // Bin37 lies in [32,40), band16. 0.5 peak is -6.0206 dB, code49140.
    assert_eq!(bands.0[0][16], 49_140);
    assert_eq!(bands.0[1][16], 49_140);
    assert!(value.window[99].min[0] < -0.49 && value.window[99].max[0] > 0.49);
    assert_eq!(value.window[99].min[0], -value.window[99].max[1]);
    assert_eq!(cache.cached_envelope(time(12)), Some(value.window[99]));
    assert_eq!(cache.cached(time(12)), Some(value.window[99].peak()));
    assert_eq!(
        cache.evaluate_window(time(12), &|| false, |_, _, _| panic!("same cache")),
        Ok(value.window)
    );
}

#[test]
fn later_and_backward_queries_reuse_exactly_one_canonical_prefix() {
    let mut direct = spectrum(120);
    let positions = RefCell::new(Vec::new());
    let late = direct
        .evaluate_spectrum(time(120), &|| false, |position, output, stop| {
            positions.borrow_mut().push(position);
            tone(position, output, stop)
        })
        .unwrap();
    assert_eq!(*positions.borrow(), (0..120).map(time).collect::<Vec<_>>());
    let old = direct
        .evaluate_spectrum(time(5), &|| false, |_, _, _| panic!("no backwards remix"))
        .unwrap();
    let mut sequential = spectrum(120);
    for count in 1..=120 {
        sequential
            .evaluate_spectrum(time(count), &|| false, tone)
            .unwrap();
    }
    assert_eq!(sequential.cached_spectrum(time(120)), Some(late));
    assert_eq!(sequential.cached_spectrum(time(5)), Some(old));
    assert_eq!(direct.cached_spectrum(time(121)), None);
    assert_eq!(direct.completed_buckets(), 120);
}

#[test]
fn non_spectrum_modes_reject_before_polling_rendering_or_changing_history() {
    for mode in [PayloadMode::Peaks, PayloadMode::Waveform] {
        let mut cache = Cache::with_config(AnalysisConfig {
            mode,
            max_buckets: 3,
        })
        .unwrap();
        cache.evaluate(time(2), &|| false, dc).unwrap();
        let old_peak = cache.cached(time(2));
        let polls = Cell::new(0);
        for at in [Time(i64::MIN), Time::ZERO, time(2), Time::MAX] {
            assert_eq!(cache.cached_spectrum(at), None);
            assert_eq!(cache.cached_spectrum_bucket(at), None);
            assert_eq!(
                cache.evaluate_spectrum(
                    at,
                    &|| {
                        polls.set(polls.get() + 1);
                        true
                    },
                    |_, _, _| panic!("wrong mode cannot mix")
                ),
                Err(LevelError::SpectrumUnavailable)
            );
        }
        assert_eq!(polls.get(), 0);
        assert_eq!(cache.completed_buckets(), 2);
        assert_eq!(cache.cached(time(2)), old_peak);
        assert!(!cache.is_interrupted());
    }
}
