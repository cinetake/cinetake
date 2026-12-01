//! O(1) saved volume observation only, without keys, clocks or source lookups.
use super::{ClipAudioGain, TrackGain};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipAudioGain {
    let volume = &clip.audio.volume;
    if !volume.keyframes.is_empty() {
        return ClipAudioGain::Custom {};
    }
    match TrackGain::from_saved(volume.value) {
        TrackGain::Finite { linear_gain } => ClipAudioGain::Constant { linear_gain },
        TrackGain::Invalid {} => ClipAudioGain::Invalid {},
    }
}

#[cfg(test)]
#[path = "clip_gain/tests.rs"]
mod tests;
