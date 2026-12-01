//! Clip fades and the volume envelope.

use std::f64::consts::FRAC_PI_2;

use ct_model::{AudioProps, Time};

/// Gain `x` of the way into a fade in (0 = silent start, 1 = full level).
///
/// A quarter sine: it rises quickly at first, which the ear hears as an even fade,
/// and a fade out laid over a fade in of the same length (a crossfade between two
/// tracks) keeps the power constant, since sin² + cos² = 1.
pub fn fade_in_curve(x: f64) -> f32 {
    (x.clamp(0.0, 1.0) * FRAC_PI_2).sin() as f32
}

/// Gain `x` of the way into a fade out (0 = full level, 1 = silent end).
pub fn fade_out_curve(x: f64) -> f32 {
    fade_in_curve(1.0 - x)
}

/// Fade lengths that fit into a clip of `duration`. Fades that are longer together
/// than the clip are both shortened in proportion, so that they meet.
pub fn fitted_fades(fade_in: Time, fade_out: Time, duration: Time) -> (Time, Time) {
    let (fade_in, fade_out) = (
        fade_in.clamp_min(Time::ZERO),
        fade_out.clamp_min(Time::ZERO),
    );
    let duration = duration.clamp_min(Time::ZERO);
    let total = fade_in.ticks() as i128 + fade_out.ticks() as i128;
    if total <= duration.ticks() as i128 || total == 0 {
        return (fade_in, fade_out);
    }
    let fitted_in = (fade_in.ticks() as i128 * duration.ticks() as i128 / total) as i64;
    (Time(fitted_in), duration - Time(fitted_in))
}

/// Gain of the clip's fades at clip-local time `t`.
pub fn fade_gain(audio: &AudioProps, duration: Time, t: Time) -> f32 {
    let (fade_in, fade_out) = fitted_fades(audio.fade_in, audio.fade_out, duration);
    let mut gain = 1.0;
    if fade_in > Time::ZERO && t < fade_in {
        gain *= fade_in_curve(t.ticks() as f64 / fade_in.ticks() as f64);
    }
    let out_start = duration - fade_out;
    if fade_out > Time::ZERO && t > out_start {
        gain *= fade_out_curve((t - out_start).ticks() as f64 / fade_out.ticks() as f64);
    }
    gain
}

/// Gain of a clip at clip-local time `t`: volume envelope times fades (track volume
/// and ducking come on top).
pub fn clip_gain(audio: &AudioProps, duration: Time, t: Time) -> f32 {
    audio.volume.at(t).max(0.0) * fade_gain(audio, duration, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(seconds: f64) -> Time {
        Time::from_seconds(seconds)
    }

    #[test]
    fn curve_reference_values() {
        assert_eq!(fade_in_curve(0.0), 0.0);
        assert!((fade_in_curve(0.5) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert!((fade_in_curve(1.0 / 3.0) - 0.5).abs() < 1e-6);
        assert_eq!(fade_in_curve(1.0), 1.0);
        assert_eq!(fade_in_curve(-1.0), 0.0, "clamped");
        assert!((fade_out_curve(0.25) - fade_in_curve(0.75)).abs() < 1e-7);
        // Equal power across a crossfade.
        for i in 0..=10 {
            let x = i as f64 / 10.0;
            let power = fade_in_curve(x).powi(2) + fade_out_curve(x).powi(2);
            assert!((power - 1.0).abs() < 1e-6, "x = {x}");
        }
    }

    #[test]
    fn fades_shrink_to_fit_the_clip() {
        assert_eq!(fitted_fades(s(1.0), s(1.0), s(4.0)), (s(1.0), s(1.0)));
        assert_eq!(fitted_fades(s(3.0), s(1.0), s(2.0)), (s(1.5), s(0.5)));
        assert_eq!(
            fitted_fades(s(9.0), Time::ZERO, s(2.0)),
            (s(2.0), Time::ZERO)
        );
    }

    #[test]
    fn fade_gain_over_a_clip() {
        let audio = AudioProps {
            fade_in: s(1.0),
            fade_out: s(2.0),
            ..Default::default()
        };
        let d = s(10.0);
        assert_eq!(fade_gain(&audio, d, Time::ZERO), 0.0);
        assert!((fade_gain(&audio, d, s(0.5)) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert_eq!(fade_gain(&audio, d, s(1.0)), 1.0);
        assert_eq!(fade_gain(&audio, d, s(5.0)), 1.0);
        assert_eq!(fade_gain(&audio, d, s(8.0)), 1.0);
        assert!((fade_gain(&audio, d, s(9.0)) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert!(fade_gain(&audio, d, s(10.0)) < 1e-6);
        assert_eq!(fade_gain(&AudioProps::default(), d, Time::ZERO), 1.0);
    }

    #[test]
    fn clip_gain_combines_envelope_and_fades() {
        let mut audio = AudioProps {
            fade_in: s(1.0),
            ..Default::default()
        };
        audio.volume.set_at(Time::ZERO, 0.5, true);
        audio.volume.set_at(s(4.0), 1.0, true);
        audio.volume.keyframes[0].easing = ct_model::Easing::Linear;
        let gain = clip_gain(&audio, s(4.0), s(0.5));
        let expected = (0.5 + 0.5 * 0.125) * std::f32::consts::FRAC_1_SQRT_2;
        assert!((gain - expected).abs() < 1e-6, "{gain} vs {expected}");
        assert!((clip_gain(&audio, s(4.0), s(2.0)) - 0.75).abs() < 1e-6);
    }
}
