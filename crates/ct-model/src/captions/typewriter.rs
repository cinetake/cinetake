//! Visual text reveal only; this curve contains no word or speech alignment.
use super::CaptionFade;
use crate::{Animatable, Easing, Time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
/// Cue-local visual reveal. The complete cue text remains the persistence and
/// subtitle-interchange source; this is not word or speech alignment.
pub struct CaptionTypewriter {
    pub reveal: CaptionFade,
}

impl CaptionTypewriter {
    /// Explicit linear visual reveal. Zero is instant full text; invalid bounds
    /// refuse without altering an existing/custom curve.
    pub fn with_reveal_duration(cue_duration: Time, reveal_duration: Time) -> Option<Self> {
        if cue_duration <= Time::ZERO
            || reveal_duration < Time::ZERO
            || reveal_duration > cue_duration
        {
            return None;
        }
        let mut opacity = Animatable::constant(1.0);
        if reveal_duration > Time::ZERO {
            opacity.set_at(Time::ZERO, 0.0, true);
            opacity.set_at(reveal_duration, 1.0, true);
            for key in &mut opacity.keyframes {
                key.easing = Easing::Linear;
            }
        }
        Some(Self {
            reveal: CaptionFade { opacity },
        })
    }

    /// Recognizes only the exact canonical authored form. Outside/extra keys,
    /// altered base/easing or trim-preserved phase remain custom and untouched.
    pub fn reveal_duration(&self, cue_duration: Time) -> Option<Time> {
        let keys = &self.reveal.opacity.keyframes;
        let duration = match keys.as_slice() {
            [] => Time::ZERO,
            [_, end] => end.time,
            _ => return None,
        };
        let canonical = Self::with_reveal_duration(cue_duration, duration)?;
        let exact = self.reveal.opacity.value.to_bits() == canonical.reveal.opacity.value.to_bits()
            && keys.len() == canonical.reveal.opacity.keyframes.len()
            && keys
                .iter()
                .zip(&canonical.reveal.opacity.keyframes)
                .all(|(a, b)| {
                    a.time == b.time
                        && a.value.to_bits() == b.value.to_bits()
                        && a.easing == b.easing
                });
        exact.then_some(duration)
    }

    /// Reveals in 400 ms or half the cue, whichever is shorter. One-tick and
    /// invalid nonpositive lengths remain fully visible without coincident keys.
    pub fn preset(duration: Time) -> Self {
        let mut opacity = Animatable::constant(1.0);
        let edge = Time((duration.ticks() / 2).min(Time::from_millis(400).ticks()));
        if edge > Time::ZERO {
            opacity.set_at(Time::ZERO, 0.0, true);
            opacity.set_at(edge, 1.0, true);
            for key in &mut opacity.keyframes {
                key.easing = Easing::Linear;
            }
        }
        Self {
            reveal: CaptionFade { opacity },
        }
    }

    /// Samples the temporal reveal fraction; text segmentation belongs to rendering.
    pub fn progress_at(&self, local: Time) -> f32 {
        self.reveal.opacity_at(local)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        self.reveal.validate()
    }
}

#[cfg(test)]
mod duration_tests;

impl crate::Timeline {
    pub fn uses_caption_typewriters(&self) -> bool {
        self.captions.cues.iter().any(|cue| cue.typewriter.is_some())
            || self.tracks.iter().flat_map(|track| &track.clips).any(|clip| {
                matches!(&clip.source, crate::ClipSource::Group(group) if group.timeline.uses_caption_typewriters())
            })
    }
}

impl crate::Project {
    pub fn uses_caption_typewriters(&self) -> bool {
        self.timeline.uses_caption_typewriters()
    }
}
