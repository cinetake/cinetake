use super::*;

#[test]
fn waveform_interruption_keeps_only_complete_signed_prefix_and_requires_fresh_retry() {
    let mut cache = waveform(3);
    cache
        .evaluate(time(1), &|| false, |position, output, _| {
            fill(position, output);
            Ok(())
        })
        .unwrap();
    let calls = Cell::new(0);
    assert_eq!(
        cache.evaluate_window(time(3), &|| false, |position, output, _| {
            assert_eq!(position, time(1));
            calls.set(calls.get() + 1);
            output.fill(999.0);
            Err(LevelError::Interrupted)
        }),
        Err(LevelError::Interrupted)
    );
    assert_eq!(calls.get(), 1);
    assert_eq!(cache.completed_buckets(), 1);
    assert_eq!(cache.cached_envelope(time(2)), None);
    assert_eq!(cache.cached_window(time(2)), None);
    assert_eq!(cache.cached_envelope(time(1)), Some(expected(0)));
    assert_eq!(cache.cached_window(time(1)).unwrap()[99], expected(0));
    for at in [Time::ZERO, time(1), time(3)] {
        assert_eq!(
            cache.evaluate_window(at, &|| false, |_, _, _| panic!(
                "terminal mixed state cannot resume"
            )),
            Err(LevelError::Interrupted)
        );
    }
    let mut fresh = waveform(3);
    let positions = RefCell::new(Vec::new());
    let result = fresh
        .evaluate_window(time(3), &|| false, |position, output, _| {
            positions.borrow_mut().push(position);
            fill(position, output);
            Ok(())
        })
        .unwrap();
    assert_eq!(*positions.borrow(), [time(0), time(1), time(2)]);
    assert_eq!(result[99], expected(2));
}

#[test]
fn cancellation_before_or_after_render_never_commits_a_waveform_bucket() {
    for after_render in [false, true] {
        let mut cache = waveform(2);
        let stop = Cell::new(!after_render);
        let rendered = Cell::new(0);
        assert_eq!(
            cache.evaluate_window(time(1), &|| stop.get(), |_, output, _| {
                rendered.set(rendered.get() + 1);
                output.fill(0.25);
                stop.set(true);
                Ok(())
            }),
            Err(LevelError::Interrupted)
        );
        assert_eq!(rendered.get(), usize::from(after_render));
        assert_eq!(cache.completed_buckets(), 0);
        assert_eq!(cache.cached_envelope(time(1)), None);
        assert_eq!(
            cache.cached_window(Time::ZERO),
            Some([StereoEnvelope::default(); WINDOW_BUCKETS])
        );
        assert!(cache.is_interrupted());
        assert_eq!(
            cache.evaluate_window(Time::ZERO, &|| false, |_, _, _| panic!("no implicit retry")),
            Err(LevelError::Interrupted)
        );
    }
}

#[test]
fn nonfinite_samples_are_terminal_without_publishing_partial_extrema() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for index in [0, BUCKET_FRAMES * 2 - 1] {
            let mut cache = waveform(3);
            cache
                .evaluate(time(1), &|| false, |position, output, _| {
                    fill(position, output);
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                cache.evaluate_window(time(2), &|| false, |_, output, _| {
                    output.fill(0.25);
                    output[index] = bad;
                    Ok(())
                }),
                Err(LevelError::NonFiniteSamples)
            );
            assert_eq!(cache.completed_buckets(), 1);
            assert_eq!(cache.cached_envelope(time(2)), None);
            assert_eq!(cache.cached_envelope(time(1)), Some(expected(0)));
            assert_eq!(cache.cached_window(time(1)).unwrap()[99], expected(0));
            assert_eq!(
                cache.evaluate_window(Time::ZERO, &|| false, |_, _, _| panic!(
                    "nonfinite failure is terminal"
                )),
                Err(LevelError::NonFiniteSamples)
            );
            assert!(!cache.is_interrupted());
        }
    }
}
