//! Camera ownership at an ordinary group boundary.

use super::*;
use crate::camera::CameraError;

impl Timeline {
    pub(super) fn group_camera_role(
        &self,
        clips: &[ClipRef],
        start: Time,
        end: Time,
    ) -> EditResult<bool> {
        let mut role = None;
        for location in clips {
            let track = &self.tracks[location.track];
            if !track.clips[location.index].source.has_video() {
                continue;
            }
            if role.is_some_and(|role| role != track.camera_exempt) {
                return Err(CameraError::MixedTracks.into());
            }
            role = Some(track.camera_exempt);
        }
        let exempt = role.unwrap_or(false);
        if self.camera.is_some()
            && self.captions.camera_follow == exempt
            && self
                .captions
                .cues
                .iter()
                .any(|cue| cue.start < end && cue.end > start)
        {
            return Err(CameraError::CaptionOwnership.into());
        }
        Ok(exempt)
    }
}
