//! Used-only fade requirements and shared recursive visual-curve validation.

use crate::captions::CaptionTrack;
use crate::{ClipSource, Project, Timeline};

impl CaptionTrack {
    pub(crate) fn validate_fades(&self) -> Result<(), String> {
        for cue in &self.cues {
            for (fade, error) in
                cue.fade
                    .iter()
                    .map(|fade| (fade, "caption fade key time is out of range"))
                    .chain(cue.typewriter.iter().map(|effect| {
                        (
                            &effect.reveal,
                            "caption typewriter key time is out of range",
                        )
                    }))
                    .chain(cue.slide_in.iter().map(|effect| {
                        (
                            &effect.progress,
                            "caption slide-in key time is out of range",
                        )
                    }))
                    .chain(cue.motion.iter().map(|effect| {
                        (&effect.progress, "caption motion key time is out of range")
                    }))
            {
                fade.validate().map_err(str::to_owned)?;
                if fade
                    .opacity
                    .keyframes
                    .iter()
                    .any(|key| cue.start.ticks().checked_add(key.time.ticks()).is_none())
                {
                    return Err(error.into());
                }
            }
        }
        Ok(())
    }
}

impl Timeline {
    pub fn uses_caption_fades(&self) -> bool {
        self.captions.cues.iter().any(|cue| cue.fade.is_some())
            || self.tracks.iter().flat_map(|track| &track.clips).any(|clip| {
                matches!(&clip.source, ClipSource::Group(group) if group.timeline.uses_caption_fades())
            })
    }

    pub(crate) fn validate_caption_fades(&self) -> Result<(), String> {
        self.captions.validate_fades()?;
        for clip in self.tracks.iter().flat_map(|track| &track.clips) {
            if let ClipSource::Group(group) = &clip.source {
                group.timeline.validate_caption_fades()?;
            }
        }
        Ok(())
    }
}

impl Project {
    pub fn uses_caption_fades(&self) -> bool {
        self.timeline.uses_caption_fades()
    }
}
