use super::*;

fn fft_position(cache: &Cache) -> u64 {
    match &cache.buckets {
        Buckets::Spectrum { analyzer, .. } => analyzer.position(),
        _ => panic!("expected opt-in FFT"),
    }
}

#[test]
fn bad_full_bucket_never_advances_fft_or_publishes_partial_history() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for index in [0, BUCKET_FRAMES * 2 - 1] {
            let mut cache = spectrum(7);
            let prefix = cache.evaluate_spectrum(time(6), &|| false, tone).unwrap();
            assert_eq!(
                cache.evaluate_spectrum(time(7), &|| false, |_, output, _| {
                    output.fill(0.5);
                    output[index] = bad;
                    Ok(())
                }),
                Err(LevelError::NonFiniteSamples)
            );
            assert_eq!(cache.completed_buckets(), 6);
            assert_eq!(fft_position(&cache), 6 * 480);
            assert_eq!(cache.cached_spectrum(time(6)), Some(prefix));
            assert_eq!(cache.cached_spectrum(time(7)), None);
            assert_eq!(cache.cached_spectrum_bucket(time(7)), None);
            assert_eq!(
                cache.evaluate_spectrum(time(6), &|| false, |_, _, _| panic!("terminal error")),
                Err(LevelError::NonFiniteSamples)
            );
        }
    }
}

#[test]
fn cancellation_before_after_or_inside_render_leaves_only_the_complete_prefix() {
    for kind in 0..3 {
        let mut cache = spectrum(8);
        let prefix = cache.evaluate_spectrum(time(6), &|| false, tone).unwrap();
        let stop = Cell::new(kind == 0);
        let renders = Cell::new(0);
        let result = cache.evaluate_spectrum(time(8), &|| stop.get(), |_, output, _| {
            renders.set(renders.get() + 1);
            output.fill(0.75);
            if kind == 1 {
                stop.set(true);
                Ok(())
            } else {
                Err(LevelError::Interrupted)
            }
        });
        assert_eq!(result, Err(LevelError::Interrupted));
        assert_eq!(renders.get(), usize::from(kind != 0));
        assert_eq!(cache.completed_buckets(), 6);
        assert_eq!(fft_position(&cache), 6 * 480);
        assert_eq!(cache.cached_spectrum(time(6)), Some(prefix));
        assert_eq!(cache.cached_spectrum(time(7)), None);
        assert!(cache.is_interrupted());
        assert_eq!(
            cache.evaluate_spectrum(Time::ZERO, &|| false, |_, _, _| panic!(
                "fresh retry required"
            )),
            Err(LevelError::Interrupted)
        );
    }
}

#[test]
fn a_fresh_retry_rebuilds_fft_history_from_zero() {
    let mut interrupted = spectrum(8);
    interrupted
        .evaluate_spectrum(time(6), &|| false, tone)
        .unwrap();
    assert_eq!(
        interrupted.evaluate_spectrum(time(7), &|| false, |_, _, _| Err(LevelError::Interrupted)),
        Err(LevelError::Interrupted)
    );
    let mut fresh = spectrum(8);
    let positions = RefCell::new(Vec::new());
    let result = fresh
        .evaluate_spectrum(time(8), &|| false, |position, output, stop| {
            positions.borrow_mut().push(position);
            tone(position, output, stop)
        })
        .unwrap();
    assert_eq!(*positions.borrow(), (0..8).map(time).collect::<Vec<_>>());
    assert_eq!(result.bands.unwrap().0[0][16], 49_140);
    assert_eq!(fft_position(&fresh), 8 * 480);
}
