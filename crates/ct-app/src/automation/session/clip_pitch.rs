//! O(1) saved scalar observation; volume keys never create a pitch custom state.
use super::{ClipAudioPitch, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipAudioPitch {
    ClipPoseValue::from_saved(clip.audio.pitch).map_or(ClipAudioPitch::Invalid {}, |semitones| {
        ClipAudioPitch::Finite { semitones }
    })
}

#[cfg(test)]
#[path = "clip_pitch/tests.rs"]
mod tests;
