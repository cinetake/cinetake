//! Raw metadata does not infer support, setter permission or effective keying.
use super::*;
use ct_model::{ClipSource, MediaId, Time, effects::ChromaKey};
use serde_json::json;

#[test]
fn chroma_raw_read_keeps_none_default_legacy_negative_zero_and_invalid_distinct() {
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
    assert_eq!(inspect(&clip), ClipChromaKey::None {});
    clip.effects.chroma_key = Some(ChromaKey::default());
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"finite","color":[0,177,64],"tolerance":"0.25","softness":"0.1","despill":"0.5"})
    );
    let raw = ChromaKey {
        color: [1, 2, 3],
        tolerance: 2.0,
        softness: -0.0,
        despill: -1.0,
    };
    clip.effects.chroma_key = Some(raw);
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"finite","color":[1,2,3],"tolerance":"2","softness":"-0","despill":"-1"})
    );
    assert_eq!(
        clip.effects.chroma_key.unwrap().softness.to_bits(),
        (-0.0_f32).to_bits()
    );
    for invalid in [
        ChromaKey {
            tolerance: f32::NAN,
            ..raw
        },
        ChromaKey {
            softness: f32::INFINITY,
            ..raw
        },
        ChromaKey {
            despill: f32::NEG_INFINITY,
            ..raw
        },
    ] {
        clip.effects.chroma_key = Some(invalid);
        assert_eq!(inspect(&clip), ClipChromaKey::Invalid {});
    }
}
