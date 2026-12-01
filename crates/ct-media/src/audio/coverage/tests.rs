use super::*;

#[test]
fn invalid_clocks_and_counts_reject_without_advancing_an_accepted_prefix() {
    for (tb, rate, frames) in [
        (Rational(0, 1), 48_000, 127),
        (Rational(1, 0), 48_000, 127),
        (Rational(1, 48_000), 384_000, 127),
        (Rational(1, 48_000), 48_000, usize::MAX),
    ] {
        let mut coverage = Coverage::new(tb, 0, 48_000);
        assert_eq!(
            coverage.input(Some(0), Some(0), Time::ZERO, rate, frames, true),
            Err(AudioTimingError::InvalidClock)
        );
        assert!(coverage.input.is_none());
        assert_eq!(coverage.snapshot(), None);
    }
    let mut coverage = Coverage::new(Rational(1, 48_000), 0, 48_000);
    coverage
        .input(Some(0), None, Time::ZERO, 48_000, 127, true)
        .unwrap();
    let expected = Time::from_samples(127, 48_000);
    assert_eq!(
        coverage.input(
            Some(128),
            Some(128),
            Time::from_samples(128, 48_000),
            48_000,
            113,
            true
        ),
        Err(AudioTimingError::TimestampMismatch {
            expected: 127,
            actual: 128
        })
    );
    coverage
        .input(Some(127), None, expected, 48_000, 113, true)
        .unwrap();
    assert_eq!(coverage.input.unwrap().frames, 240);
    coverage.input(None, None, Time::MAX, 0, 0, true).unwrap();
    assert_eq!(
        coverage.input.unwrap().frames,
        240,
        "empty frames do not change the clock"
    );
}

#[test]
fn converted_output_must_be_exact_and_bad_output_does_not_advance_its_counter() {
    let mut coverage = Coverage::new(Rational(1, 44_100), 0, 48_000);
    coverage
        .input(Some(0), Some(0), Time::ZERO, 44_100, 441, true)
        .unwrap();
    let end = Time::from_millis(10);
    assert_eq!(
        coverage.output(Time::from_ticks(1), end, 480),
        Err(AudioTimingError::OutputPosition)
    );
    assert_eq!(coverage.output_frames, 0);
    assert_eq!(
        coverage.output(Time::ZERO, end + Time::from_ticks(1), 480),
        Err(AudioTimingError::OutputPosition)
    );
    coverage.output(Time::ZERO, end, 480).unwrap();
    assert_eq!(coverage.snapshot().unwrap().end, end);
    coverage.output_frames = u64::MAX;
    assert_eq!(
        coverage.output(end, end, 1),
        Err(AudioTimingError::InvalidClock)
    );
}

#[test]
fn mapped_sample_disagreement_is_not_hidden_by_compatible_reported_timestamps() {
    let mut coverage = Coverage::new(Rational(1, 1000), 0, 48_000);
    coverage
        .input(Some(0), Some(0), Time::ZERO, 48_000, 127, true)
        .unwrap();
    let mapped = Time::from_samples(128, 48_000);
    assert_eq!(
        coverage.input(Some(3), Some(3), mapped, 48_000, 113, true),
        Err(AudioTimingError::MappedPosition)
    );
    assert_eq!(coverage.input.unwrap().frames, 127);
}
