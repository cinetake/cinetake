//! A counted input origin must be established before finer PTS can be normalized.

use super::*;

#[test]
fn invalid_raw_timestamps_discard_proof_without_inventing_a_source_edit() {
    for timestamp in [i64::MAX, i64::MIN + 1] {
        let mut clock = clock(0);
        let anchor = prefix(&mut clock);
        let fallback = Time::from_millis(7);
        assert_eq!(
            clock.position(Some(timestamp), CONVERTED, 127, fallback),
            fallback
        );
        assert!(!clock.discontinuity());
        assert_eq!(
            clock.position(Some(51_291), CONVERTED, 127, anchor),
            Time::from_samples(51_291, NATIVE)
        );
        assert!(!clock.discontinuity());
    }
}

const NATIVE: u32 = 48_000;
const CONVERTED: u32 = 44_100;

fn clock(start: i64) -> DecodeClock {
    DecodeClock::new(Rational(1, NATIVE as i32), start, NATIVE)
}

fn mux(time: Time, start: i64) -> i64 {
    (time + Time::from_samples(start, NATIVE)).to_rational(1, i64::from(NATIVE))
}

fn prefix(clock: &mut DecodeClock) -> Time {
    for index in 0..49 {
        let at = Time::from_samples(index * 1024, NATIVE);
        assert_eq!(clock.position(Some(index * 1024), NATIVE, 1024, at), at);
        assert!(!clock.discontinuity());
    }
    clock.reset_rate();
    Time::from_samples(49 * 1024, NATIVE)
}

#[test]
fn integral_native_prefix_proves_a_fractional_new_rate_origin() {
    let mut clock = clock(0);
    let anchor = prefix(&mut clock);
    let mut count = 0;
    for frames in [1024, 127, 113, 480, 511, 1024] {
        let expected = anchor + Time::from_samples(count, CONVERTED);
        let timestamp = mux(expected, 0);
        assert_eq!(
            clock.position(Some(timestamp), CONVERTED, frames, expected),
            expected
        );
        assert!(!clock.discontinuity());
        count += frames as i64;
    }
}

#[test]
fn proven_one_sample_gaps_and_overlaps_force_a_new_segment() {
    for shift in [-1, 1] {
        let mut clock = clock(0);
        let anchor = prefix(&mut clock);
        assert_eq!(
            clock.position(Some(49 * 1024), CONVERTED, 1024, anchor),
            anchor
        );
        let expected = anchor + Time::from_samples(1024, CONVERTED);
        let actual = anchor + Time::from_samples(1024 + shift, CONVERTED);
        let timestamp = mux(actual, 0);
        assert_ne!(timestamp, mux(expected, 0));
        let raw = Time::from_samples(timestamp, NATIVE);
        assert_eq!(
            clock.position(Some(timestamp), CONVERTED, 127, expected),
            raw
        );
        assert!(
            clock.discontinuity(),
            "a real {shift}-sample edit stays visible"
        );
        // A discontinuity does not prove the newly quantized origin. Preserve the
        // legacy mapping rather than promote this same-rate restart to proof.
        let next = raw + Time::from_samples(127, CONVERTED);
        let timestamp = mux(next, 0);
        assert_eq!(
            clock.position(Some(timestamp), CONVERTED, 113, next),
            Time::from_samples(timestamp, NATIVE)
        );
        assert!(!clock.discontinuity());
    }
}

#[test]
fn a_quantized_first_origin_does_not_acquire_counted_proof() {
    for next in [1120, 1121, 1122] {
        let mut clock = clock(0);
        assert_eq!(
            clock.position(Some(7), CONVERTED, 1024, Time::ZERO),
            Time::from_samples(7, NATIVE)
        );
        let fallback = Time::from_samples(7, NATIVE) + Time::from_samples(1024, CONVERTED);
        assert_eq!(
            clock.position(Some(next), CONVERTED, 127, fallback),
            Time::from_samples(next, NATIVE)
        );
        assert!(!clock.discontinuity());
    }
}

#[test]
fn full_seek_reset_loses_proof_but_rate_reset_retains_it() {
    let mut clock = clock(0);
    let anchor = prefix(&mut clock);
    assert_eq!(
        clock.position(Some(49 * 1024), CONVERTED, 1024, anchor),
        anchor
    );
    clock.reset();
    assert_eq!(
        clock.position(Some(7), CONVERTED, 1024, Time::ZERO),
        Time::from_samples(7, NATIVE)
    );
    assert_eq!(
        clock.position(
            Some(1121),
            CONVERTED,
            127,
            Time::from_samples(1030, CONVERTED)
        ),
        Time::from_samples(1121, NATIVE)
    );
    assert!(!clock.discontinuity());
    clock.reset();
    let anchor = prefix(&mut clock);
    assert_eq!(
        clock.position(Some(49 * 1024), CONVERTED, 1024, anchor),
        anchor
    );
    let expected = anchor + Time::from_samples(1024, CONVERTED);
    assert_eq!(
        clock.position(Some(51_291), CONVERTED, 127, expected),
        expected
    );
}

#[test]
fn missing_and_empty_frames_cannot_invent_or_erase_a_proven_origin() {
    let mut missing = clock(0);
    assert_eq!(missing.position(None, NATIVE, 1024, Time::ZERO), Time::ZERO);
    missing.reset_rate();
    let first = Time::from_samples(7, NATIVE);
    assert_eq!(missing.position(Some(7), CONVERTED, 1024, first), first);
    assert_eq!(
        missing.position(
            Some(1121),
            CONVERTED,
            127,
            first + Time::from_samples(1024, CONVERTED)
        ),
        Time::from_samples(1121, NATIVE)
    );
    assert!(!missing.discontinuity());

    let mut known = clock(0);
    let anchor = prefix(&mut known);
    assert_eq!(known.position(None, CONVERTED, 1024, anchor), anchor);
    let expected = anchor + Time::from_samples(1024, CONVERTED);
    assert_eq!(known.position(None, CONVERTED, 0, expected), expected);
    assert_eq!(
        known.position(Some(51_291), CONVERTED, 127, expected),
        expected
    );
    assert!(!known.discontinuity());
}

#[test]
fn absolute_container_rounding_handles_negative_origins_and_start_offsets() {
    for (start, first) in [(-10, 0), (10, -4), (0, -4)] {
        let mut clock = clock(start);
        let initial = Time::from_samples(first, NATIVE);
        assert_eq!(
            clock.position(Some(start + first), NATIVE, 1, initial),
            initial
        );
        clock.reset_rate();
        let anchor = Time::from_samples(first + 1, NATIVE);
        assert_eq!(
            clock.position(Some(start + first + 1), 32_000, 1, anchor),
            anchor
        );
        let expected = anchor + Time::from_samples(1, 32_000);
        let timestamp = mux(expected, start);
        assert_eq!(
            clock.position(Some(timestamp), 32_000, 1, expected),
            expected
        );
        assert!(!clock.discontinuity(), "absolute tie with start {start}");
    }
}

#[test]
fn coarse_and_unrepresentable_sample_grids_keep_the_legacy_mapping() {
    let mut coarse = DecodeClock::new(Rational(1, 1000), 0, NATIVE);
    assert_eq!(
        coarse.position(Some(0), CONVERTED, 1024, Time::ZERO),
        Time::ZERO
    );
    let expected = Time::from_samples(1024, CONVERTED);
    assert_eq!(
        coarse.position(Some(23), CONVERTED, 127, expected),
        expected
    );
    assert!(!coarse.discontinuity());

    // This first point is representable, but a 384 kHz sample is 1837.5 ticks.
    let mut fractional_ticks = DecodeClock::new(Rational(1, 768_000), 0, NATIVE);
    assert_eq!(
        fractional_ticks.position(Some(0), 384_000, 1, Time::ZERO),
        Time::ZERO
    );
    fractional_ticks.reset_rate();
    let at = Time::from_rational(2, 1, 768_000);
    assert_eq!(fractional_ticks.position(Some(2), CONVERTED, 1024, at), at);
    let raw = Time::from_rational(17_835, 1, 768_000);
    assert_eq!(
        fractional_ticks.position(Some(17_835), CONVERTED, 127, raw),
        raw
    );
    assert!(!fractional_ticks.discontinuity());
}
