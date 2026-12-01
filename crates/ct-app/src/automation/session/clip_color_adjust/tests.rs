//! Raw metadata remains independent of source/adoption/render eligibility.
use super::*;
use ct_model::{ClipSource, MediaId, Time, effects::ColorAdjust};
use serde_json::json;

#[test]
fn built_in_color_raw_read_keeps_none_neutral_legacy_negative_zero_and_invalid_distinct() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: None,
            audio_stream: Some(3),
        },
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    assert_eq!(inspect(&clip), ClipColorAdjust::None {});
    clip.effects.color = Some(ColorAdjust::NEUTRAL);
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"finite","brightness":"0","contrast":"0","saturation":"0","temperature":"0","gamma":"1"})
    );
    let raw = ColorAdjust {
        brightness: 2.0,
        contrast: -0.0,
        saturation: -2.0,
        temperature: 100.0,
        gamma: 0.0,
    };
    clip.effects.color = Some(raw);
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"finite","brightness":"2","contrast":"-0","saturation":"-2","temperature":"100","gamma":"0"})
    );
    assert_eq!(
        clip.effects.color.unwrap().contrast.to_bits(),
        (-0.0_f32).to_bits()
    );
    for invalid in [
        ColorAdjust {
            brightness: f32::NAN,
            ..raw
        },
        ColorAdjust {
            contrast: f32::INFINITY,
            ..raw
        },
        ColorAdjust {
            saturation: f32::NEG_INFINITY,
            ..raw
        },
        ColorAdjust {
            temperature: f32::NAN,
            ..raw
        },
        ColorAdjust {
            gamma: f32::INFINITY,
            ..raw
        },
    ] {
        clip.effects.color = Some(invalid);
        assert_eq!(inspect(&clip), ClipColorAdjust::Invalid {});
    }
}
