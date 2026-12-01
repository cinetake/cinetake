//! Refuse a partial picture pause that would leave a group member playing over silence.

use super::*;

impl Timeline {
    /// Check the current candidate before a hold/freeze cuts sounds or separates their
    /// saved groups. A tiny head may be dropped, but a surviving tail still moves
    /// after the inserted silence. Locked pictures and sounds on magnetic tracks
    /// keep their existing independent-edit rules.
    pub(in crate::timeline) fn check_picture_sound_cuts(
        &self,
        at: Time,
        pictures: &[ClipId],
        sounds: &PausedSounds,
    ) -> EditResult<()> {
        let positions = self.positions();
        let mut paused_groups = HashSet::new();
        for id in pictures {
            let Some(&(track, index)) = positions.get(id) else {
                continue;
            };
            let Some(group) = self.tracks[track].clips[index].sync_group else {
                continue;
            };
            if paused_groups.contains(&group) {
                continue;
            }
            // Attribute each sound to the picture that pauses it. An explicitly
            // reattached sound can have no group of its own, and an unrelated
            // picture in this event must not borrow another group's paused sound.
            let pauses_sound = sounds.of(&[*id]).iter().any(|sound| {
                let Some(&(track, index)) = positions.get(sound) else {
                    return false;
                };
                let track = &self.tracks[track];
                let clip = &track.clips[index];
                !track.locked
                    && !track.magnetic
                    && clip.start < at
                    && clip.end() - at >= MIN_CLIP_DURATION
            });
            if pauses_sound {
                paused_groups.insert(group);
            }
        }
        if paused_groups.is_empty() {
            return Ok(());
        }
        let pictures: HashSet<_> = pictures.iter().copied().collect();
        let picture_keeps_playing = self
            .tracks
            .iter()
            .filter(|track| !track.locked)
            .flat_map(|track| &track.clips)
            .any(|clip| {
                // Unknown-length movies cannot be frozen but still advance their
                // source clock. Colors and annotations are not recording pictures.
                matches!(
                    clip.source,
                    ClipSource::Media {
                        video_stream: Some(_),
                        ..
                    } | ClipSource::Group(_)
                ) && !clip.is_still()
                    && !pictures.contains(&clip.id)
                    && clip.start < at
                    && at < clip.end()
                    && clip
                        .sync_group
                        .is_some_and(|group| paused_groups.contains(&group))
            });
        if picture_keeps_playing {
            Err(EditError::Overlap)
        } else {
            Ok(())
        }
    }
}
