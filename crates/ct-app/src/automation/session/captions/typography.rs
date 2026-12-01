//! Two raw saved f32 values, with no text layout, validity or font lookup.
use super::*;

pub(super) fn observe(cue: &ct_model::captions::Caption) -> CaptionTypography {
    CaptionTypography {
        size: ClipPoseValue::from_saved(cue.style.text.size),
        margin: ClipPoseValue::from_saved(cue.style.margin),
    }
}
