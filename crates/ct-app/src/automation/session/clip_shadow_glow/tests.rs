//! Read observations are independent from style eligibility and the UI domain.
use super::*;
use ct_model::{
    ClipSource, MediaId, Time,
    effects::{DropShadow, Glow},
};
use serde_json::json;

#[test]
fn shadow_glow_raw_read_keeps_independent_none_alpha_zero_legacy_and_invalid_states() {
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
    assert_eq!(
        inspect(&clip),
        ClipShadowGlow {
            shadow: ClipShadow::None {},
            glow: ClipGlow::None {}
        }
    );
    clip.effects.shadow = Some(DropShadow {
        color: [1, 2, 3, 0],
        offset: [-0.0, 0.0],
        blur: 0.0,
    });
    clip.effects.glow = Some(Glow {
        color: [4, 5, 6, 0],
        radius: -0.0,
        intensity: 0.0,
    });
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"shadow":{"state":"finite","color":[1,2,3,0],"offset_x":"-0","offset_y":"0","blur":"0"},"glow":{"state":"finite","color":[4,5,6,0],"radius":"-0","intensity":"0"}})
    );
    assert_eq!(
        clip.effects.shadow.unwrap().offset[0].to_bits(),
        (-0.0_f32).to_bits()
    );
    clip.effects.shadow = Some(DropShadow {
        color: [7, 8, 9, 10],
        offset: [-401.0, 500.0],
        blur: -1.0,
    });
    clip.effects.glow = Some(Glow {
        color: [11, 12, 13, 14],
        radius: 151.0,
        intensity: 3.0,
    });
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"shadow":{"state":"finite","color":[7,8,9,10],"offset_x":"-401","offset_y":"500","blur":"-1"},"glow":{"state":"finite","color":[11,12,13,14],"radius":"151","intensity":"3"}})
    );
    clip.effects.shadow.as_mut().unwrap().offset[0] = f32::NAN;
    let read = inspect(&clip);
    assert_eq!(read.shadow, ClipShadow::Invalid {});
    assert!(matches!(read.glow, ClipGlow::Finite { .. }));
    clip.effects.shadow = None;
    clip.effects.glow.as_mut().unwrap().intensity = f32::INFINITY;
    assert_eq!(
        inspect(&clip),
        ClipShadowGlow {
            shadow: ClipShadow::None {},
            glow: ClipGlow::Invalid {}
        }
    );
}
