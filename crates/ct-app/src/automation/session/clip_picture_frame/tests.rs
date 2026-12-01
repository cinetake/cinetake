//! Raw metadata is independent of current style-path and UI-domain eligibility.
use super::*;
use ct_model::{
    ClipSource, MediaId, Time,
    effects::{Border, RoundedCorners},
};
use serde_json::json;

#[test]
fn picture_frame_raw_read_keeps_independent_none_zero_legacy_and_invalid_states() {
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
        ClipPictureFrame {
            corners: ClipCorners::None {},
            border: ClipBorder::None {}
        }
    );
    clip.effects.corners = Some(RoundedCorners { radius: 0.0 });
    clip.effects.border = Some(Border {
        color: [1, 2, 3, 0],
        width: -0.0,
    });
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"corners":{"state":"finite","radius":"0"},"border":{"state":"finite","color":[1,2,3,0],"width":"-0"}})
    );
    assert_eq!(
        clip.effects.border.unwrap().width.to_bits(),
        (-0.0_f32).to_bits()
    );
    clip.effects.corners = Some(RoundedCorners { radius: -1.0 });
    clip.effects.border = Some(Border {
        color: [4, 5, 6, 7],
        width: 101.0,
    });
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"corners":{"state":"finite","radius":"-1"},"border":{"state":"finite","color":[4,5,6,7],"width":"101"}})
    );
    clip.effects.corners = Some(RoundedCorners { radius: f32::NAN });
    let read = inspect(&clip);
    assert_eq!(read.corners, ClipCorners::Invalid {});
    assert!(matches!(read.border, ClipBorder::Finite { .. }));
    clip.effects.corners = None;
    clip.effects.border = Some(Border {
        color: [4, 5, 6, 7],
        width: f32::INFINITY,
    });
    assert_eq!(
        inspect(&clip),
        ClipPictureFrame {
            corners: ClipCorners::None {},
            border: ClipBorder::Invalid {}
        }
    );
}
