//! Whole-cue horizontal entry progress on the caption's local clock.

use super::CaptionFade;
use crate::{Animatable, Easing, Time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptionSlideIn {
    /// Linear/held progression from the offset to the normal stacked position.
    pub progress: CaptionFade,
}

impl CaptionSlideIn {
    /// Slide in over 250 ms or half the cue, whichever is shorter.
    pub fn preset(duration: Time) -> Self {
        let edge = Time((duration.ticks() / 2).min(Time::from_millis(250).ticks()));
        let mut opacity = Animatable::constant(1.0);
        if edge > Time::ZERO {
            opacity.set_at(Time::ZERO, 0.0, true);
            opacity.set_at(edge, 1.0, true);
            for key in &mut opacity.keyframes {
                key.easing = Easing::Linear;
            }
        }
        Self {
            progress: CaptionFade { opacity },
        }
    }

    pub fn progress_at(&self, local: Time) -> f32 {
        self.progress.opacity_at(local)
    }
}

impl crate::Timeline {
    pub fn uses_caption_slide_in(&self) -> bool {
        self.captions.cues.iter().any(|cue| cue.slide_in.is_some())
            || self.tracks.iter().flat_map(|track| &track.clips).any(|clip| {
                matches!(&clip.source, crate::ClipSource::Group(group) if group.timeline.uses_caption_slide_in())
            })
    }
}
