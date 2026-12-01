use ct_model::captions::CaptionFade;
use ct_model::{Animatable, Easing, Keyframe, Time};

#[path = "caption_fade/persistence.rs"]
mod persistence;

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_001,
        "{actual} != {expected}"
    );
}

#[test]
fn ordinary_preset_has_exact_linear_entry_plateau_and_exit() {
    let fade = CaptionFade::preset(Time::from_millis(1000));
    fade.validate().unwrap();
    let knots = fade
        .opacity
        .keyframes
        .iter()
        .map(|key| (key.time, key.value))
        .collect::<Vec<_>>();
    assert_eq!(
        knots,
        [
            (Time::ZERO, 0.0),
            (Time::from_millis(200), 1.0),
            (Time::from_millis(800), 1.0),
            (Time::from_millis(1000), 0.0)
        ]
    );
    for (millis, expected) in [
        (-10, 0.0),
        (0, 0.0),
        (50, 0.25),
        (100, 0.5),
        (200, 1.0),
        (500, 1.0),
        (800, 1.0),
        (900, 0.5),
        (1000, 0.0),
        (1200, 0.0),
    ] {
        near(fade.opacity_at(Time::from_millis(millis)), expected);
    }
}

#[test]
fn short_and_odd_tick_presets_reach_full_opacity_without_duplicate_keys() {
    let short = CaptionFade::preset(Time::from_millis(200));
    assert_eq!(short.opacity.keyframes.len(), 3);
    for (millis, expected) in [(0, 0.0), (50, 0.5), (100, 1.0), (150, 0.5), (200, 0.0)] {
        near(short.opacity_at(Time::from_millis(millis)), expected);
    }
    for duration in [2, 3, 7] {
        let fade = CaptionFade::preset(Time(duration));
        fade.validate().unwrap();
        near(fade.opacity_at(Time::ZERO), 0.0);
        near(fade.opacity_at(Time(duration / 2)), 1.0);
        near(fade.opacity_at(Time(duration)), 0.0);
        assert!(
            fade.opacity
                .keyframes
                .windows(2)
                .all(|pair| pair[0].time < pair[1].time)
        );
    }
}

#[test]
fn one_tick_and_nonpositive_constructor_inputs_are_safe_visible_constants() {
    for duration in [1, 0, -1, i64::MIN] {
        let fade = CaptionFade::preset(Time(duration));
        fade.validate().unwrap();
        assert!(fade.opacity.keyframes.is_empty());
        near(fade.opacity_at(Time::ZERO), 1.0);
    }
}

#[test]
fn existing_split_shift_map_and_constant_helpers_preserve_local_phase() {
    let mut fade = CaptionFade::preset(Time::from_millis(1000));
    fade.split_at(Time::from_millis(50));
    fade.shift(-Time::from_millis(100));
    fade.validate().unwrap();
    assert!(fade.opacity.keyframes[0].time < Time::ZERO);
    near(fade.opacity_at(Time::ZERO), 0.5);
    near(fade.opacity_at(Time::from_millis(50)), 0.75);
    let held = fade.held_at(Time::from_millis(50));
    for at in [-100, 0, 100, 3000] {
        near(held.opacity_at(Time::from_millis(at)), 0.75);
    }
    fade.map_times(|time| Time(time.ticks() * 2));
    near(fade.opacity_at(Time::from_millis(100)), 0.75);
    fade.validate().unwrap();
}

fn key(time: i64, value: f32, easing: Easing) -> Keyframe<f32> {
    Keyframe {
        time: Time(time),
        value,
        easing,
    }
}

fn invalid_curves() -> Vec<CaptionFade> {
    [
        Animatable::constant(f32::NAN),
        Animatable::constant(f32::INFINITY),
        Animatable::constant(-0.01),
        Animatable::constant(1.01),
        Animatable {
            value: 1.0,
            keyframes: vec![key(0, f32::NEG_INFINITY, Easing::Linear)],
        },
        Animatable {
            value: 1.0,
            keyframes: vec![key(0, 0.0, Easing::Linear), key(0, 1.0, Easing::Linear)],
        },
        Animatable {
            value: 1.0,
            keyframes: vec![key(2, 0.0, Easing::Linear), key(1, 1.0, Easing::Linear)],
        },
        Animatable {
            value: 1.0,
            keyframes: vec![key(0, 0.0, Easing::EaseInOut), key(2, 1.0, Easing::Linear)],
        },
    ]
    .into_iter()
    .map(|opacity| CaptionFade { opacity })
    .collect()
}

#[test]
fn invalid_values_easing_and_order_are_rejected() {
    for (index, fade) in invalid_curves().into_iter().enumerate() {
        assert!(fade.validate().is_err(), "accepted invalid curve {index}");
    }
    for easing in [Easing::EaseIn, Easing::EaseOut] {
        let fade = CaptionFade {
            opacity: Animatable {
                value: 1.0,
                keyframes: vec![key(0, 0.5, easing)],
            },
        };
        assert!(fade.validate().is_err());
    }
}

#[test]
fn negative_outside_keys_and_exact_holds_remain_valid() {
    let fade = CaptionFade {
        opacity: Animatable {
            value: 1.0,
            keyframes: vec![
                key(-10, 0.25, Easing::Hold),
                key(10, 0.75, Easing::Linear),
                key(20, 1.0, Easing::Linear),
            ],
        },
    };
    fade.validate().unwrap();
    near(fade.opacity_at(Time(9)), 0.25);
    near(fade.opacity_at(Time(10)), 0.75);
    near(fade.opacity_at(Time(15)), 0.875);
}

#[test]
fn splitting_before_first_key_and_constants_preserves_allowed_easing() {
    for mut fade in [
        CaptionFade::preset(Time::from_millis(1000)),
        CaptionFade {
            opacity: Animatable::constant(0.75),
        },
    ] {
        let before = fade.clone();
        fade.split_at(Time(-10));
        fade.split_at(Time(-20));
        fade.validate().unwrap();
        for at in [-100, -20, -10, 0, 10, 1000] {
            near(fade.opacity_at(Time(at)), before.opacity_at(Time(at)));
        }
    }
}

#[test]
fn wide_sampling_saturating_shift_and_collapsed_keys_are_safe() {
    let mut fade = CaptionFade {
        opacity: Animatable {
            value: 1.0,
            keyframes: vec![
                key(i64::MIN, 0.0, Easing::Linear),
                key(i64::MAX, 1.0, Easing::Linear),
            ],
        },
    };
    fade.validate().unwrap();
    near(fade.opacity_at(Time::ZERO), 0.5);
    near(fade.opacity_at(Time(i64::MIN)), 0.0);
    near(fade.opacity_at(Time(i64::MAX)), 1.0);
    fade.split_at(Time::ZERO);
    fade.validate().unwrap();
    assert_eq!(fade.opacity.keyframes.len(), 3);
    near(fade.opacity_at(Time(i64::MIN / 2)), 0.25);
    near(fade.opacity_at(Time(i64::MAX / 2)), 0.75);
    fade.shift(Time(-1));
    fade.validate().unwrap();
    assert_eq!(fade.opacity.keyframes[0].time, Time(i64::MIN));
    near(fade.opacity_at(Time::ZERO), 0.5);
    let mut collapsed = CaptionFade {
        opacity: Animatable {
            value: 1.0,
            keyframes: vec![
                key(i64::MAX - 1, 0.25, Easing::Linear),
                key(i64::MAX, 0.75, Easing::Linear),
            ],
        },
    };
    collapsed.shift(Time(10));
    collapsed.validate().unwrap();
    assert_eq!(collapsed.opacity.keyframes.len(), 1);
    assert_eq!(collapsed.opacity.keyframes[0].time, Time(i64::MAX));
    near(collapsed.opacity_at(Time(i64::MAX)), 0.75);
    fade.map_times(|time| {
        if time < Time::ZERO {
            Time(i64::MIN)
        } else {
            Time(i64::MAX)
        }
    });
    fade.validate().unwrap();
    near(fade.opacity_at(Time::ZERO), 0.75);
}
