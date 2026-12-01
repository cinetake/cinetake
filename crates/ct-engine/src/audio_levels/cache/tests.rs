//! Deterministic cache/commit tests use the same private render boundary as production.

use super::*;
use std::cell::{Cell, RefCell};

mod cancellation;

fn time(bucket: i64) -> Time {
    Time::from_samples(bucket * BUCKET_FRAMES as i64, SAMPLE_RATE)
}

fn fill(position: Time, output: &mut [f32]) {
    assert_eq!(output.len(), BUCKET_FRAMES * 2);
    let bucket = position.to_samples(SAMPLE_RATE) / BUCKET_FRAMES as i64;
    let scale = 2.0_f32.powi(-(bucket as i32));
    output.fill(0.0);
    output[0] = 0.25 * scale;
    output[1] = -0.5 * scale;
    output[BUCKET_FRAMES * 2 - 2] = -0.75 * scale;
    output[BUCKET_FRAMES * 2 - 1] = 0.125 * scale;
}

fn expected(index: usize) -> StereoPeak {
    let scale = 2.0_f32.powi(-(index as i32));
    StereoPeak([0.75 * scale, 0.5 * scale])
}

#[test]
fn level_grid_uses_complete_buckets_and_both_channel_peaks() {
    let mut cache = Cache::new(4).unwrap();
    let positions = RefCell::new(Vec::new());
    for (at, wanted, completed) in [
        (Time(i64::MIN), StereoPeak::default(), 0),
        (Time::ZERO, StereoPeak::default(), 0),
        (time(1) - Time(1), StereoPeak::default(), 0),
        (time(1), expected(0), 1),
        (time(1) + Time(1), expected(0), 1),
        (time(2) - Time(1), expected(0), 1),
        (time(2), expected(1), 2),
    ] {
        assert_eq!(
            cache.evaluate(at, &|| false, |position, output, _| {
                positions
                    .borrow_mut()
                    .push(position.to_samples(SAMPLE_RATE));
                fill(position, output);
                Ok(())
            }),
            Ok(wanted),
            "at {at:?}"
        );
        assert_eq!(cache.completed_buckets(), completed);
    }
    assert_eq!(*positions.borrow(), [0, 480]);
}

#[test]
fn cached_revisits_never_render_or_reset_the_completed_prefix() {
    let mut cache = Cache::new(16).unwrap();
    let calls = Cell::new(0);
    assert_eq!(cache.cached(time(3)), None);
    assert_eq!(
        cache.evaluate(time(12), &|| false, |position, output, _| {
            assert_eq!(position, time(calls.get()));
            calls.set(calls.get() + 1);
            fill(position, output);
            Ok(())
        }),
        Ok(expected(11))
    );
    for bucket in [12, 2, 7, 1, 12] {
        assert_eq!(
            cache.evaluate(time(bucket), &|| false, |_, _, _| {
                panic!("a completed bucket must not render again")
            }),
            Ok(expected(bucket as usize - 1))
        );
    }
    assert_eq!(calls.get(), 12);
    assert_eq!(cache.completed_buckets(), 12);
}

#[test]
fn invalid_budget_and_extreme_time_do_not_render_or_allocate() {
    assert!(matches!(
        Cache::new(MAX_BUCKETS + 1),
        Err(LevelError::InvalidBudget)
    ));
    assert!(matches!(
        Cache::new(usize::MAX),
        Err(LevelError::InvalidBudget)
    ));
    let mut cache = Cache::new(MAX_BUCKETS).unwrap();
    let result = cache.evaluate(Time::MAX, &|| false, |_, _, _| {
        panic!("an unsupported request must be rejected before rendering")
    });
    assert!(
        matches!(result, Err(LevelError::CacheLimit { requested, limit })
        if requested > MAX_BUCKETS as u64 && limit == MAX_BUCKETS)
    );
    assert_eq!(cache.completed_buckets(), 0);
    assert_eq!(cache.buckets.capacity(), 0);
    assert!(!cache.is_interrupted());
}

#[test]
fn zero_budget_is_valid_for_the_silent_pre_bucket_interval() {
    let mut cache = Cache::new(0).unwrap();
    for at in [Time::ZERO, time(1) - Time(1)] {
        assert_eq!(
            cache.evaluate(at, &|| false, |_, _, _| {
                panic!("no complete bucket exists yet")
            }),
            Ok(StereoPeak::default())
        );
    }
    assert_eq!(cache.cached(Time(i64::MIN)), Some(StereoPeak::default()));
    assert_eq!(cache.buckets.capacity(), 0);
}

#[test]
fn requesting_a_bucket_with_zero_budget_returns_the_exact_limit() {
    let mut cache = Cache::new(0).unwrap();
    assert_eq!(
        cache.evaluate(time(1), &|| false, |_, _, _| {
            panic!("zero-budget rejection precedes the mixer")
        }),
        Err(LevelError::CacheLimit {
            requested: 1,
            limit: 0
        })
    );
}

#[test]
fn cache_growth_is_capped_and_budget_errors_do_not_poison_existing_work() {
    let mut cache = Cache::new(33).unwrap();
    let at = time(33);
    assert_eq!(
        cache.evaluate(at, &|| false, |_, output, _| {
            output.fill(0.0);
            Ok(())
        }),
        Ok(StereoPeak::default())
    );
    assert_eq!(cache.completed_buckets(), 33);
    assert!(cache.buckets.capacity() <= 33);
    assert!(cache.buckets.capacity() * std::mem::size_of::<StereoPeak>() <= 33 * 8);
    assert_eq!(
        cache.evaluate(time(34), &|| false, |_, _, _| {
            panic!("budget rejection must not render another block")
        }),
        Err(LevelError::CacheLimit {
            requested: 34,
            limit: 33
        })
    );
    assert_eq!(
        cache.evaluate(at, &|| false, |_, _, _| {
            panic!("a budget rejection must retain completed data")
        }),
        Ok(StereoPeak::default())
    );
    assert!(!cache.is_interrupted());
}

#[test]
fn non_finite_mixed_samples_are_terminal_and_never_committed() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut cache = Cache::new(3).unwrap();
        assert_eq!(
            cache.evaluate(time(1), &|| false, |position, output, _| {
                fill(position, output);
                Ok(())
            }),
            Ok(expected(0))
        );
        assert_eq!(
            cache.evaluate(time(2), &|| false, |_, output, _| {
                output.fill(0.0);
                output[17] = bad;
                Ok(())
            }),
            Err(LevelError::NonFiniteSamples)
        );
        assert_eq!(cache.completed_buckets(), 1);
        assert_eq!(cache.cached(time(1)), Some(expected(0)));
        assert_eq!(cache.cached(time(2)), None);
        assert_eq!(
            cache.evaluate(time(3), &|| false, |_, _, _| {
                panic!("failed analysis must not resume mutated mixer history")
            }),
            Err(LevelError::NonFiniteSamples)
        );
    }
}
