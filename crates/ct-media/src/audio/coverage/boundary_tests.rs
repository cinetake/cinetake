//! Independent boundary checks for canonical timing evidence.
use super::*;

#[test]
fn fine_container_clock_may_round_inside_the_same_native_sample() {
    let mut coverage = Coverage::new(Rational(1, 90_000), 0, 48_000);
    coverage
        .input(Some(0), Some(0), Time::ZERO, 44_100, 127, true)
        .unwrap();
    // 127 samples are 259.183... container ticks. Requiring equal Time values
    // would reject this valid fine-clock rounding, despite its unchanged sample.
    let reported = 259;
    let mapped = Time::from_ticks(reported * 7_840);
    assert_ne!(mapped, Time::from_samples(127, 44_100));
    coverage
        .input(Some(reported), Some(reported), mapped, 44_100, 314, true)
        .unwrap();
    coverage
        .output(Time::ZERO, Time::from_millis(10), 480)
        .unwrap();
    let evidence = coverage.snapshot().unwrap();
    assert_eq!(evidence.output_frames, 480);
    assert_eq!(evidence.end, Time::from_millis(10));
    assert_eq!(
        evidence.precision,
        AudioTimingPrecision::QuantizedConsistent
    );
}

#[test]
fn absolute_timestamp_half_ties_preserve_nonzero_and_negative_origins() {
    for (start_ts, origin_ticks, first_pts, second_pts) in [
        (-2, TICKS_PER_SECOND / 2_000, -2, -1),
        (2, -TICKS_PER_SECOND / 2_000, 2, 3),
    ] {
        let origin = Time::from_ticks(origin_ticks);
        let mut coverage = Coverage::new(Rational(1, 1_000), start_ts, 48_000);
        coverage
            .input(Some(first_pts), None, origin, 48_000, 48, true)
            .unwrap();
        coverage
            .input(
                Some(second_pts),
                None,
                origin + Time::from_millis(1),
                48_000,
                48,
                true,
            )
            .unwrap();
        coverage
            .output(origin, origin + Time::from_millis(2), 96)
            .unwrap();
        let evidence = coverage.snapshot().unwrap();
        assert_eq!(evidence.origin, origin);
        assert_eq!(evidence.end, origin + Time::from_millis(2));
        assert_eq!(evidence.output_frames, 96);
    }
}

#[test]
fn coarse_clock_evidence_cannot_distinguish_a_hidden_subquantum_gap() {
    let mut coverage = Coverage::new(Rational(1, 1_000), 0, 48_000);
    for (index, reported_ms) in [0, 10, 20].into_iter().enumerate() {
        let counted = index as i64 * 480;
        // Both uninterrupted source time and a one-sample gap after block one
        // have these same reported PTS. A canonical counted mapping therefore
        // cannot prove which source history occurred.
        let hidden_gap = if index == 0 { counted } else { counted + 1 };
        assert_eq!(
            Time::from_samples(hidden_gap, 48_000).to_rational(1, 1_000),
            reported_ms
        );
        coverage
            .input(
                Some(reported_ms),
                Some(reported_ms),
                Time::from_samples(counted, 48_000),
                48_000,
                480,
                true,
            )
            .unwrap();
    }
    coverage
        .output(Time::ZERO, Time::from_millis(30), 1_440)
        .unwrap();
    assert_eq!(
        coverage.snapshot().unwrap().precision,
        AudioTimingPrecision::QuantizedConsistent
    );
}

#[test]
fn representable_initial_timestamp_must_not_accept_an_overflowing_sample_end() {
    let origin = Time::MAX;
    let mut coverage = Coverage::new(Rational(1, TICKS_PER_SECOND as i32), 0, 48_000);
    assert_eq!(
        coverage.input(Some(i64::MAX), Some(i64::MAX), origin, 48_000, 1, true),
        Err(AudioTimingError::InvalidClock)
    );
    assert!(coverage.input.is_none());
    assert_eq!(coverage.snapshot(), None);
}
