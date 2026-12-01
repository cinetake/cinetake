//! Signed-envelope contracts through the production cache/render boundary.
use super::*;
use std::cell::{Cell, RefCell};

mod bounds;
mod cancellation;

fn time(count: i64) -> Time {
    Time::from_samples(count * BUCKET_FRAMES as i64, SAMPLE_RATE)
}

fn waveform(limit: usize) -> Cache {
    Cache::with_config(AnalysisConfig {
        mode: PayloadMode::Waveform,
        max_buckets: limit,
    })
    .unwrap()
}

fn expected(index: usize) -> StereoEnvelope {
    let scale = (index + 1) as f32 / 256.0;
    StereoEnvelope {
        min: [scale, -4.0 * scale],
        max: [2.0 * scale, -3.0 * scale],
    }
}

fn fill(position: Time, output: &mut [f32]) {
    let bucket = position.to_samples(SAMPLE_RATE) as usize / BUCKET_FRAMES;
    let value = expected(bucket);
    for pair in output.as_chunks_mut::<2>().0 {
        pair.copy_from_slice(&value.min);
    }
    output[BUCKET_FRAMES * 2 - 2..].copy_from_slice(&value.max);
}

#[test]
fn signed_dc_keeps_both_channel_signs_without_inventing_zero_crossings() {
    for pair in [[0.25_f32, 0.5], [-0.25, -0.5], [0.25, -0.5], [0.0, 0.0]] {
        let mut cache = waveform(1);
        let window = cache
            .evaluate_window(time(1), &|| false, |_, output, _| {
                for frame in output.as_chunks_mut::<2>().0 {
                    frame.copy_from_slice(&pair);
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            window[WINDOW_BUCKETS - 1],
            StereoEnvelope {
                min: pair,
                max: pair
            }
        );
        assert!(
            window[..WINDOW_BUCKETS - 1]
                .iter()
                .all(|value| *value == StereoEnvelope::default())
        );
        assert_eq!(cache.cached(time(1)), Some(StereoPeak(pair.map(f32::abs))));
        assert_eq!(
            cache.cached_envelope(time(1)),
            Some(window[WINDOW_BUCKETS - 1])
        );
    }
}

#[test]
fn envelope_uses_first_and_last_samples_and_derives_the_existing_peak_view() {
    let mut cache = waveform(3);
    let peak = cache
        .evaluate(time(2), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        })
        .unwrap();
    assert_eq!(peak, StereoPeak([4.0 / 256.0, 8.0 / 256.0]));
    assert_eq!(cache.cached_envelope(time(1)), Some(expected(0)));
    assert_eq!(cache.cached_envelope(time(2)), Some(expected(1)));
    assert_eq!(cache.cached_envelope(time(3)), None);
    let value = StereoEnvelope {
        min: [-0.75, 0.125],
        max: [0.25, 0.5],
    };
    assert_eq!(value.peak(), StereoPeak([0.75, 0.5]));
}

#[test]
fn windows_use_only_complete_buckets_and_pad_before_origin() {
    let mut cache = waveform(2);
    for at in [Time(i64::MIN), Time::ZERO, time(1) - Time(1)] {
        assert_eq!(
            cache.evaluate_window(at, &|| false, |_, _, _| panic!("no complete bucket")),
            Ok([StereoEnvelope::default(); WINDOW_BUCKETS])
        );
    }
    assert_eq!(cache.cached_window(time(1)), None);
    cache
        .evaluate_window(time(2), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        })
        .unwrap();
    for at in [time(1), time(1) + Time(1), time(2) - Time(1)] {
        let window = cache.cached_window(at).unwrap();
        assert_eq!(window[99], expected(0));
        assert!(
            window[..99]
                .iter()
                .all(|value| *value == StereoEnvelope::default()),
            "precomputed next bucket cannot leak into an earlier window"
        );
    }
    let at_two = cache.cached_window(time(2)).unwrap();
    assert_eq!((at_two[98], at_two[99]), (expected(0), expected(1)));
}

#[test]
fn full_windows_are_chronological_and_backward_queries_reuse_one_prefix() {
    let mut cache = waveform(111);
    let positions = RefCell::new(Vec::new());
    let late = cache
        .evaluate_window(time(110), &|| false, |position, output, _| {
            positions.borrow_mut().push(position);
            fill(position, output);
            Ok(())
        })
        .unwrap();
    assert_eq!(*positions.borrow(), (0..110).map(time).collect::<Vec<_>>());
    assert_eq!(late, std::array::from_fn(|index| expected(index + 10)));
    assert_eq!(cache.cached_window(time(111)), None);
    let old = cache
        .evaluate_window(time(20), &|| false, |_, _, _| {
            panic!("cached history must not restart or render")
        })
        .unwrap();
    assert!(
        old[..80]
            .iter()
            .all(|value| *value == StereoEnvelope::default())
    );
    assert_eq!(&old[80..], &(0..20).map(expected).collect::<Vec<_>>());
    assert_eq!(cache.completed_buckets(), 110);
}

#[test]
fn peak_mode_rejects_waveform_queries_without_render_or_state_mutation() {
    let mut cache = Cache::new(2).unwrap();
    let polls = Cell::new(0);
    for at in [Time(i64::MIN), Time::ZERO, time(1), Time::MAX] {
        assert_eq!(cache.cached_envelope(at), None);
        assert_eq!(cache.cached_window(at), None);
        assert_eq!(
            cache.evaluate_window(
                at,
                &|| {
                    polls.set(polls.get() + 1);
                    true
                },
                |_, _, _| panic!("unsupported waveform mode cannot render")
            ),
            Err(LevelError::WaveformUnavailable)
        );
    }
    assert_eq!(polls.get(), 0);
    assert_eq!(cache.completed_buckets(), 0);
    assert!(!cache.is_interrupted());
    let peak = cache
        .evaluate(time(1), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        })
        .unwrap();
    assert_eq!(peak, StereoPeak([2.0 / 256.0, 4.0 / 256.0]));
    assert_eq!(cache.cached_window(time(1)), None);
}
