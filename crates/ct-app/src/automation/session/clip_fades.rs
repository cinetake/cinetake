//! O(1) saved ticks, even on silent clips or legacy negative/oversized values.
use super::{ClipAudioFades, I64};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipAudioFades {
    ClipAudioFades {
        fade_in: I64(clip.audio.fade_in.ticks()),
        fade_out: I64(clip.audio.fade_out.ticks()),
    }
}
