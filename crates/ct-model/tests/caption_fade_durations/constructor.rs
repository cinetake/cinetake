use super::*;

#[test]
fn asymmetric_edges_have_independent_half_samples_and_literal_knots() {
    let fade = CaptionFade::with_durations(
        Time::from_millis(1000),
        Time::from_millis(500),
        Time::from_millis(100),
    )
    .unwrap();
    fade.validate().unwrap();
    assert_eq!(fade.opacity.value, 1.0);
    let expected = [(0, 0.0), (500, 1.0), (900, 1.0), (1000, 0.0)]
        .map(|(ms, value)| (Time::from_millis(ms).ticks(), value, Easing::Linear));
    assert_eq!(knots(&fade), expected);
    for (ms, expected) in [
        (-1, 0.0),
        (0, 0.0),
        (250, 0.5),
        (500, 1.0),
        (700, 1.0),
        (900, 1.0),
        (950, 0.5),
        (1000, 0.0),
        (1001, 0.0),
    ] {
        near(fade.opacity_at(Time::from_millis(ms)), expected);
    }
}

#[test]
fn zero_edges_and_touching_middle_preserve_exact_endpoints() {
    for (entry, exit, expected) in [
        (0, 3, vec![(0, 1.0), (7, 1.0), (10, 0.0)]),
        (4, 0, vec![(0, 0.0), (4, 1.0), (10, 1.0)]),
        (4, 6, vec![(0, 0.0), (4, 1.0), (10, 0.0)]),
        (0, 10, vec![(0, 1.0), (10, 0.0)]),
        (10, 0, vec![(0, 0.0), (10, 1.0)]),
    ] {
        let fade = CaptionFade::with_durations(Time(10), Time(entry), Time(exit)).unwrap();
        assert_eq!(fade, curve(&expected));
        fade.validate().unwrap();
    }
    let constant = CaptionFade::with_durations(Time(10), Time::ZERO, Time::ZERO).unwrap();
    assert!(constant.opacity.keyframes.is_empty());
    assert_eq!(constant.opacity.value, 1.0);
    for time in [-1, 0, 5, 10, 11] {
        near(constant.opacity_at(Time(time)), 1.0);
    }
}

#[test]
fn one_tick_explicit_edges_keep_normal_semantics_and_old_default_visible() {
    let constant = CaptionFade::with_durations(Time(1), Time(0), Time(0)).unwrap();
    assert_eq!(constant, CaptionFade::preset(Time(1)));
    assert_eq!(constant.opacity_at(Time::ZERO), 1.0);
    let exit = CaptionFade::with_durations(Time(1), Time(0), Time(1)).unwrap();
    assert_eq!(exit, curve(&[(0, 1.0), (1, 0.0)]));
    assert_eq!(exit.opacity_at(Time::ZERO), 1.0);
    let entry = CaptionFade::with_durations(Time(1), Time(1), Time(0)).unwrap();
    assert_eq!(entry, curve(&[(0, 0.0), (1, 1.0)]));
    assert_eq!(entry.opacity_at(Time::ZERO), 0.0);
    assert!(CaptionFade::with_durations(Time(1), Time(1), Time(1)).is_none());
}

#[test]
fn invalid_bounds_and_extreme_sums_are_rejected_without_overflow() {
    for (duration, entry, exit) in [
        (0, 0, 0),
        (-1, 0, 0),
        (i64::MIN, 0, 0),
        (10, -1, 0),
        (10, 0, -1),
        (10, i64::MIN, i64::MAX),
        (10, 11, 0),
        (10, 0, 11),
        (10, 5, 6),
        (i64::MAX, i64::MAX, 1),
        (i64::MAX, i64::MAX, i64::MAX),
    ] {
        assert!(
            CaptionFade::with_durations(Time(duration), Time(entry), Time(exit)).is_none(),
            "accepted duration={duration}, entry={entry}, exit={exit}"
        );
    }
}

#[test]
fn nonmillisecond_and_max_tick_edges_are_exact_without_rescaling() {
    let fade = CaptionFade::with_durations(Time(101), Time(37), Time(19)).unwrap();
    assert_eq!(fade, curve(&[(0, 0.0), (37, 1.0), (82, 1.0), (101, 0.0)]));
    let max = CaptionFade::with_durations(Time::MAX, Time(i64::MAX - 1), Time(1)).unwrap();
    assert_eq!(
        max,
        curve(&[(0, 0.0), (i64::MAX - 1, 1.0), (i64::MAX, 0.0)])
    );
    max.validate().unwrap();
    assert_eq!(max.opacity_at(Time(i64::MAX - 1)), 1.0);
    assert_eq!(max.opacity_at(Time::MAX), 0.0);
}

#[test]
fn small_tick_grid_matches_an_independent_piecewise_sample_oracle() {
    for duration in 1..=12 {
        for entry in 0..=duration {
            for exit in 0..=duration - entry {
                let fade =
                    CaptionFade::with_durations(Time(duration), Time(entry), Time(exit)).unwrap();
                fade.validate().unwrap();
                for time in 0..=duration {
                    let expected = if entry > 0 && time < entry {
                        time as f32 / entry as f32
                    } else if exit > 0 && time > duration - exit {
                        (duration - time) as f32 / exit as f32
                    } else {
                        1.0
                    };
                    near(fade.opacity_at(Time(time)), expected);
                }
            }
        }
    }
}

#[test]
fn legacy_preset_keeps_historical_knots_and_nonpositive_visible_policy() {
    for (duration, expected) in [
        (
            Time::from_millis(1000),
            vec![
                (0, 0.0),
                (141120000, 1.0),
                (564480000, 1.0),
                (705600000, 0.0),
            ],
        ),
        (Time(7), vec![(0, 0.0), (3, 1.0), (4, 1.0), (7, 0.0)]),
        (Time(2), vec![(0, 0.0), (1, 1.0), (2, 0.0)]),
    ] {
        assert_eq!(CaptionFade::preset(duration), curve(&expected));
    }
    for duration in [1, 0, -1, i64::MIN] {
        let fade = CaptionFade::preset(Time(duration));
        assert_eq!(fade, curve(&[]));
    }
}
