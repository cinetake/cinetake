//! Inject at the actual Cache rendering boundary, not an unrelated error mapper.
use super::*;
use crate::mixer::TrackBusError;
use std::cell::Cell;

fn end(count: i64) -> Time {
    Time::from_samples(count * BUCKET_FRAMES as i64, SAMPLE_RATE)
}

#[test]
fn render_failure_keeps_its_exact_terminal_reason_and_only_the_completed_prefix() {
    for mode in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        for error in [
            LevelError::Source(TrackBusError::NonContiguous),
            LevelError::Source(TrackBusError::PositionOverflow),
            LevelError::Allocation,
            LevelError::Interrupted,
        ] {
            let mut cache = Cache::with_config(AnalysisConfig {
                mode,
                max_buckets: 8,
            })
            .unwrap();
            let calls = Cell::new(0);
            cache
                .evaluate(end(5), &|| false, |position, output, _| {
                    assert_eq!(position, end(calls.get()));
                    calls.set(calls.get() + 1);
                    for frame in output.as_chunks_mut::<2>().0 {
                        *frame = [0.125, -0.25];
                    }
                    Ok(())
                })
                .unwrap();
            let peak = cache.cached(end(5));
            let window = cache.cached_window(end(5));
            let spectrum = cache.cached_spectrum(end(5));
            assert_eq!(peak, Some(StereoPeak([0.125, 0.25])));
            if mode == PayloadMode::Spectrum {
                assert!(
                    spectrum
                        .unwrap()
                        .bands
                        .unwrap()
                        .0
                        .iter()
                        .flatten()
                        .any(|value| *value > 0)
                );
            }
            let stop = Cell::new(false);
            assert_eq!(
                cache.evaluate(end(7), &|| stop.get(), |position, output, _| {
                    assert_eq!(position, end(5));
                    calls.set(calls.get() + 1);
                    output.fill(999.0);
                    // A later cancellation must not overwrite the render's first error.
                    stop.set(true);
                    Err(error)
                }),
                Err(error),
                "{mode:?}"
            );
            assert_eq!(calls.get(), 6);
            assert_eq!(cache.completed_buckets(), 5);
            assert_eq!(cache.cached(end(5)), peak);
            assert_eq!(cache.cached_window(end(5)), window);
            assert_eq!(cache.cached_spectrum(end(5)), spectrum);
            assert_eq!(cache.cached(end(6)), None);
            assert_eq!(cache.cached_window(end(6)), None);
            assert_eq!(cache.cached_spectrum(end(6)), None);
            assert_eq!(cache.is_interrupted(), error == LevelError::Interrupted);
            for at in [Time::ZERO, end(5), end(7)] {
                assert_eq!(
                    cache.evaluate(at, &|| panic!("terminal cache polled again"), |_, _, _| {
                        panic!("failed mixer must never resume at a committed prefix")
                    }),
                    Err(error)
                );
            }
            if mode.supports_waveform() {
                assert_eq!(
                    cache.evaluate_window(end(5), &|| false, |_, _, _| panic!(
                        "terminal waveform rendered"
                    )),
                    Err(error)
                );
            }
            if mode == PayloadMode::Spectrum {
                assert_eq!(
                    cache.evaluate_spectrum(end(5), &|| false, |_, _, _| panic!(
                        "terminal spectrum rendered"
                    )),
                    Err(error)
                );
            }
        }
    }
}
