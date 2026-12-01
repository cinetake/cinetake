use super::*;

#[test]
fn cancellation_before_work_is_terminal_even_for_a_later_cached_request() {
    let mut cache = Cache::new(2).unwrap();
    assert_eq!(
        cache.evaluate(time(1), &|| true, |_, _, _| {
            panic!("already cancelled work must not enter the mixer")
        }),
        Err(LevelError::Interrupted)
    );
    assert!(cache.is_interrupted());
    assert_eq!(cache.completed_buckets(), 0);
    assert_eq!(cache.cached(time(1)), None);
    assert_eq!(cache.cached(Time::ZERO), Some(StereoPeak::default()));
    assert_eq!(
        cache.evaluate(Time::ZERO, &|| false, |_, _, _| {
            panic!("retry requires a new evaluator")
        }),
        Err(LevelError::Interrupted)
    );
}

#[test]
fn interrupted_partial_mix_keeps_only_earlier_completed_buckets() {
    let mut cache = Cache::new(3).unwrap();
    assert_eq!(
        cache.evaluate(time(1), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        }),
        Ok(expected(0))
    );
    let calls = Cell::new(0);
    assert_eq!(
        cache.evaluate(time(3), &|| false, |position, output, _| {
            assert_eq!(position, time(1));
            output.fill(999.0);
            calls.set(calls.get() + 1);
            Err(LevelError::Interrupted)
        }),
        Err(LevelError::Interrupted)
    );
    assert_eq!(calls.get(), 1);
    assert_eq!(cache.completed_buckets(), 1);
    assert_eq!(cache.cached(time(1)), Some(expected(0)));
    assert_eq!(cache.cached(time(2)), None);
    assert!(cache.is_interrupted());
    for at in [time(1), time(3)] {
        assert_eq!(
            cache.evaluate(at, &|| false, |_, _, _| {
                panic!("a reset mixer must not resume at the cached prefix end")
            }),
            Err(LevelError::Interrupted)
        );
    }
}

#[test]
fn cancellation_after_successful_render_prevents_bucket_commit() {
    let mut cache = Cache::new(2).unwrap();
    let cancel = Cell::new(false);
    let returned = Cell::new(0);
    assert_eq!(
        cache.evaluate(time(1), &|| cancel.get(), |_, output, _| {
            output.fill(0.5);
            returned.set(returned.get() + 1);
            cancel.set(true);
            Ok(())
        }),
        Err(LevelError::Interrupted)
    );
    assert_eq!(returned.get(), 1, "the interruption occurred after work");
    assert_eq!(cache.completed_buckets(), 0);
    assert_eq!(cache.cached(time(1)), None);
    assert!(cache.is_interrupted());
}

#[test]
fn fresh_retry_begins_at_zero_instead_of_reusing_interrupted_source_state() {
    let mut cancelled = Cache::new(3).unwrap();
    assert_eq!(
        cancelled.evaluate(time(1), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        }),
        Ok(expected(0))
    );
    assert_eq!(
        cancelled.evaluate(time(2), &|| false, |_, _, _| Err(LevelError::Interrupted)),
        Err(LevelError::Interrupted)
    );
    let mut fresh = Cache::new(3).unwrap();
    let positions = RefCell::new(Vec::new());
    assert_eq!(
        fresh.evaluate(time(3), &|| false, |position, output, _| {
            positions.borrow_mut().push(position);
            fill(position, output);
            Ok(())
        }),
        Ok(expected(2))
    );
    assert_eq!(*positions.borrow(), [time(0), time(1), time(2)]);
    assert_eq!(cancelled.completed_buckets(), 1);
}
