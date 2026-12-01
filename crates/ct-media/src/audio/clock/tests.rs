use super::*;

fn ms_clock(rate: u32) -> DecodeClock {
    DecodeClock::new(Rational::new(1, 1000), 0, rate)
}

#[test]
fn coarse_pts_preserve_variable_frame_lengths_at_both_common_rates() {
    for rate in [44_100, 48_000] {
        let mut clock = ms_clock(rate);
        let mut sample = 0;
        for frames in [127, 113, 480, 511].into_iter().cycle().take(64) {
            let expected = Time::from_samples(sample, rate);
            let raw = expected.to_rational(1, 1000);
            let actual = clock.position(Some(raw), rate, frames, Time::ZERO);
            assert_eq!(actual, expected, "rate {rate}, source sample {sample}");
            sample += frames as i64;
        }
    }
}

#[test]
fn missing_timestamps_follow_the_known_input_sample_count() {
    let mut clock = ms_clock(48_000);
    assert_eq!(clock.position(Some(0), 48_000, 127, Time::ZERO), Time::ZERO);
    assert_eq!(
        clock.position(None, 48_000, 113, Time::ZERO),
        Time::from_samples(127, 48_000)
    );
    assert_eq!(
        clock.position(
            Some(ffmpeg_next::ffi::AV_NOPTS_VALUE),
            48_000,
            480,
            Time::ZERO
        ),
        Time::from_samples(240, 48_000)
    );
    assert_eq!(
        clock.position(Some(15), 48_000, 511, Time::ZERO),
        Time::from_samples(720, 48_000)
    );
}

#[test]
fn missing_first_timestamp_keeps_the_callers_fallback() {
    let mut clock = ms_clock(48_000);
    let fallback = Time::from_millis(73);
    assert_eq!(clock.position(None, 48_000, 127, fallback), fallback);
}

#[test]
fn large_forward_and_backward_discontinuities_remain_observable() {
    let mut clock = ms_clock(48_000);
    assert_eq!(clock.position(Some(0), 48_000, 480, Time::ZERO), Time::ZERO);
    assert_eq!(
        clock.position(Some(120), 48_000, 113, Time::ZERO),
        Time::from_millis(120)
    );
    assert_eq!(
        clock.position(Some(122), 48_000, 480, Time::ZERO),
        Time::from_samples(5873, 48_000)
    );
    assert_eq!(clock.position(Some(0), 48_000, 127, Time::ZERO), Time::ZERO);
}

#[test]
fn reset_does_not_carry_a_previous_run_into_a_seek_or_new_format() {
    let mut clock = ms_clock(48_000);
    clock.position(Some(0), 48_000, 127, Time::ZERO);
    clock.reset();
    // A first post-seek coarse timestamp is still approximate, by design.
    assert_eq!(
        clock.position(Some(21), 48_000, 113, Time::ZERO),
        Time::from_millis(21)
    );
    clock.reset();
    assert_eq!(
        clock.position(None, 48_000, 480, Time::from_millis(90)),
        Time::from_millis(90)
    );
}

#[test]
fn precise_timestamps_are_not_snapped() {
    let mut precise = DecodeClock::new(Rational::new(1, 90_000), 17, 48_000);
    for timestamp in [17, 23, 29] {
        assert_eq!(
            precise.position(Some(timestamp), 48_000, 127, Time::ZERO),
            Time::from_rational(timestamp - 17, 1, 90_000)
        );
    }
}

#[test]
fn converted_input_clock_counts_input_frames_before_any_output_delay() {
    let mut converted = ms_clock(48_000);
    let mut input_sample = 0;
    for frames in [127, 113, 1024, 511].into_iter().cycle().take(40) {
        let expected = Time::from_samples(input_sample, 44_100);
        assert_eq!(
            converted.position(
                Some(expected.to_rational(1, 1000)),
                44_100,
                frames,
                Time::ZERO
            ),
            expected
        );
        input_sample += frames as i64;
    }
    assert_eq!(
        converted.position(None, 44_100, 113, Time::ZERO),
        Time::from_samples(input_sample, 44_100)
    );
}

#[test]
fn converted_seeks_need_the_original_filter_phase_even_with_precise_timestamps() {
    for (input, output) in [
        (44_100, 48_000),
        (48_000, 44_100),
        (48_000, 96_000),
        (96_000, 48_000),
    ] {
        let clock = DecodeClock::new(Rational::new(1, input as i32), 0, output);
        assert!(clock.needs_counted_origin(input));
    }
    assert!(!DecodeClock::new(Rational::new(1, 48_000), 0, 48_000).needs_counted_origin(48_000));
}

#[test]
fn a_late_known_source_rate_defers_seek_by_counting_from_the_origin() {
    assert!(DecodeClock::new(Rational::new(1, 90_000), 0, 48_000).needs_counted_origin(0));
}

#[test]
fn precise_sample_timestamps_preserve_single_frame_gaps_and_overlaps() {
    let mut clock = DecodeClock::new(Rational::new(1, 48_000), 0, 48_000);
    for (sample, frames) in [(0, 127), (128, 113), (240, 480), (720, 37)] {
        assert_eq!(
            clock.position(Some(sample), 48_000, frames, Time::ZERO),
            Time::from_samples(sample, 48_000)
        );
    }
}

#[test]
fn shortened_frames_and_negative_preroll_keep_their_actual_sample_count() {
    let mut clock = ms_clock(48_000);
    // Model decoded priming/tail trimming with unequal frame lengths. No codec
    // packet size is assumed, and a negative first timestamp remains negative.
    let mut sample = -48;
    for frames in [37, 960, 1024, 1024, 64] {
        let expected = Time::from_samples(sample, 48_000);
        assert_eq!(
            clock.position(
                Some(expected.to_rational(1, 1000)),
                48_000,
                frames,
                Time::ZERO
            ),
            expected
        );
        sample += frames as i64;
    }
}

#[test]
fn stream_origin_is_removed_before_mapping_the_sample_clock() {
    let mut clock = DecodeClock::new(Rational::new(1, 1000), 70_000, 48_000);
    assert_eq!(
        clock.position(Some(70_000), 48_000, 127, Time::ZERO),
        Time::ZERO
    );
    assert_eq!(
        clock.position(Some(70_003), 48_000, 113, Time::ZERO),
        Time::from_samples(127, 48_000)
    );
}

#[test]
fn empty_frames_neither_establish_nor_move_a_clock() {
    let mut clock = ms_clock(48_000);
    clock.position(Some(0), 48_000, 127, Time::ZERO);
    let expected = Time::from_samples(127, 48_000);
    assert_eq!(clock.position(Some(5000), 48_000, 0, expected), expected);
    assert_eq!(clock.position(Some(3), 48_000, 113, Time::ZERO), expected);
}

#[test]
fn invalid_timebases_rates_and_frame_counts_never_enter_the_rescaler() {
    let fallback = Time::from_millis(7);
    for time_base in [
        Rational::new(0, 1),
        Rational::new(-1, 1000),
        Rational::new(1, 0),
        Rational::new(1, -1000),
    ] {
        let mut clock = DecodeClock::new(time_base, 0, 48_000);
        assert_eq!(clock.position(Some(3), 48_000, 127, fallback), fallback);
    }
    for rate in [0, u32::MAX] {
        assert_eq!(
            ms_clock(48_000).position(Some(3), rate, 127, fallback),
            fallback
        );
        assert_eq!(
            ms_clock(rate).position(Some(3), 48_000, 127, fallback),
            fallback
        );
    }
    assert_eq!(
        ms_clock(48_000).position(Some(3), 48_000, usize::MAX, fallback),
        fallback
    );
}

#[test]
fn corrupt_extreme_timestamps_cannot_wrap_project_time_or_ffi_bounds() {
    let fallback = Time::from_millis(7);
    for timestamp in [i64::MAX, i64::MIN + 1] {
        assert_eq!(
            ms_clock(48_000).position(Some(timestamp), 48_000, 127, fallback),
            fallback
        );
    }
    let mut subtraction = DecodeClock::new(Rational::new(1, 1000), i64::MIN, 48_000);
    assert_eq!(
        subtraction.position(Some(i64::MAX), 48_000, 127, fallback),
        fallback
    );
    let mut enormous_tick = DecodeClock::new(Rational::new(i32::MAX, 1), 0, i32::MAX as u32);
    assert_eq!(
        enormous_tick.position(Some(0), i32::MAX as u32, 127, fallback),
        fallback
    );
}
