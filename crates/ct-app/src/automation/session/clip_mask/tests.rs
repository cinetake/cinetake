//! Raw observation never normalizes ellipse radius or adopts source validity.
use super::*;
use ct_model::{ClipSource, MediaId, Time, effects::Mask};
use serde_json::json;

#[test]
fn mask_raw_read_keeps_none_ellipse_radius_legacy_zero_and_invalid_metadata() {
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
    assert_eq!(inspect(&clip), ClipMask::None {});
    clip.effects.mask = Some(Mask {
        shape: MaskShape::Ellipse,
        rect: [-2.0, 3.0, -0.5, 4.0],
        radius: -0.0,
        feather: 250.0,
        invert: true,
    });
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"finite","shape":"ellipse","left":"-2","top":"3","width":"-0.5","height":"4","radius":"-0","feather":"250","invert":true})
    );
    assert_eq!(
        clip.effects.mask.unwrap().radius.to_bits(),
        (-0.0_f32).to_bits()
    );
    clip.effects.mask = Some(Mask::default());
    assert!(matches!(
        inspect(&clip),
        ClipMask::Finite {
            shape: ClipMaskShape::Rectangle,
            ..
        }
    ));
    for invalid in [
        Mask {
            rect: [f32::NAN, 0.0, 0.5, 0.5],
            ..Mask::default()
        },
        Mask {
            radius: f32::INFINITY,
            ..Mask::default()
        },
        Mask {
            feather: f32::NEG_INFINITY,
            ..Mask::default()
        },
    ] {
        clip.effects.mask = Some(invalid);
        assert_eq!(inspect(&clip), ClipMask::Invalid {});
    }
}
