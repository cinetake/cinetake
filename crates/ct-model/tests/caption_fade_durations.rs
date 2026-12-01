use ct_model::captions::CaptionFade;
use ct_model::{Animatable, Easing, Keyframe, Time};

#[path = "caption_fade_durations/constructor.rs"]
mod constructor;
#[path = "caption_fade_durations/persistence.rs"]
mod persistence;
#[path = "caption_fade_durations/recognition.rs"]
mod recognition;

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_001,
        "{actual} != {expected}"
    );
}

fn curve(knots: &[(i64, f32)]) -> CaptionFade {
    CaptionFade {
        opacity: Animatable {
            value: 1.0,
            keyframes: knots
                .iter()
                .map(|&(time, value)| Keyframe {
                    time: Time(time),
                    value,
                    easing: Easing::Linear,
                })
                .collect(),
        },
    }
}

fn knots(fade: &CaptionFade) -> Vec<(i64, f32, Easing)> {
    fade.opacity
        .keyframes
        .iter()
        .map(|key| (key.time.ticks(), key.value, key.easing))
        .collect()
}
