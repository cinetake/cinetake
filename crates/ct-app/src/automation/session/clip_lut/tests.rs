//! No source admission, lookup, name projection or strength normalization on reads.
use super::*;
use ct_model::{ClipSource, MediaId, Time, effects::LutFilter};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn lut_raw_strength_read_keeps_none_zero_legacy_and_invalid_without_path_disclosure() {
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
    assert_eq!(inspect(&clip), ClipLut::None {});
    let path = PathBuf::from(r"Z:\not-opened\..\odd LUT .cube");
    for (strength, spelling) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (0.5, "0.5"),
        (-2.0, "-2"),
        (100.0, "100"),
    ] {
        clip.effects.lut = Some(LutFilter {
            path: path.clone(),
            strength,
        });
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"finite","strength":spelling})
        );
        let saved = clip.effects.lut.as_ref().unwrap();
        assert_eq!(saved.path.as_os_str(), path.as_os_str());
        assert_eq!(saved.strength.to_bits(), strength.to_bits());
    }
    for strength in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        clip.effects.lut = Some(LutFilter {
            path: PathBuf::new(),
            strength,
        });
        assert_eq!(inspect(&clip), ClipLut::Invalid {});
        assert!(
            clip.effects
                .lut
                .as_ref()
                .unwrap()
                .path
                .as_os_str()
                .is_empty()
        );
    }
}
