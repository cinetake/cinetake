//! Raw signed tick read never guesses validity, source clocks or sampled pictures.
use super::*;
use ct_model::{ClipSource, MediaId, Time, effects::MotionBlur};

#[test]
fn motion_blur_raw_read_keeps_none_zero_camera_and_invalid_legacy_ticks_exact() {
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
    assert_eq!(inspect(&clip), ClipMotionBlur::None {});
    for (exposure, include_camera) in [
        (0, false),
        (0, true),
        (-1, true),
        (i64::MAX, false),
        (i64::MIN, true),
    ] {
        clip.effects.motion_blur = Some(MotionBlur {
            exposure: Time(exposure),
            include_camera,
            include_content: false,
        });
        assert_eq!(
            inspect(&clip),
            ClipMotionBlur::Saved {
                exposure: I64(exposure),
                include_camera,
                include_content: false
            }
        );
        assert!(clip.effects.motion_blur.is_some());
    }
}
