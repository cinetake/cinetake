//! Copy a selection into a standalone composition without a wrapper camera role.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct CompositionExtract {
    pub timeline: Timeline,
    pub start: Time,
    pub duration: Time,
}

impl Timeline {
    /// Copies a composition with its own camera and original per-track roles.
    /// Unlike grouping, a mixed following/exempt selection is representable here.
    /// External matte, backdrop, audio and linked-edit dependencies still reject.
    pub fn extract_composition(&self, ids: &[ClipId]) -> EditResult<CompositionExtract> {
        if ids.is_empty() {
            return Err(EditError::Nothing);
        }
        self.validate().map_err(EditError::UnsupportedGroup)?;
        let selected: HashSet<_> = ids.iter().copied().collect();
        let refs: Vec<_> = selected
            .iter()
            .map(|id| self.find(*id).ok_or(EditError::NotFound))
            .collect::<EditResult<_>>()?;
        let lowest = refs.iter().map(|r| r.track).min().expect("selection");
        let highest = refs.iter().map(|r| r.track).max().expect("selection");
        let start = refs
            .iter()
            .map(|r| self.tracks[r.track].clips[r.index].start)
            .min()
            .expect("selection");
        let end = refs
            .iter()
            .map(|r| self.tracks[r.track].clips[r.index].end())
            .max()
            .expect("selection");
        self.check_group_boundaries(&selected, lowest, highest, start, end)?;
        let mut timeline = Timeline::default();
        for track in &self.tracks {
            if !track.clips.iter().any(|clip| selected.contains(&clip.id)) {
                continue;
            }
            let mut copied = track.clone();
            copied.clips.retain(|clip| selected.contains(&clip.id));
            for clip in &mut copied.clips {
                clip.start -= start;
            }
            timeline.tracks.push(copied);
        }
        let mut captions = self.captions.clone();
        captions.split_at(start);
        captions.split_at(end);
        timeline.captions.camera_follow = captions.camera_follow;
        timeline.captions.cues = captions
            .cues
            .into_iter()
            .filter(|cue| cue.start >= start && cue.end <= end)
            .collect();
        timeline
            .captions
            .map_times(|time| Time(time.ticks().saturating_sub(start.ticks())));
        timeline.camera = self
            .camera
            .as_ref()
            .map(|camera| camera.window(start, end))
            .transpose()?;
        timeline.markers = self
            .markers
            .iter()
            .filter(|marker| marker.time >= start && marker.time < end)
            .cloned()
            .map(|mut marker| {
                marker.time -= start;
                marker
            })
            .collect();
        timeline.retain_local_audio_sources();
        timeline.validate().map_err(EditError::UnsupportedGroup)?;
        Ok(CompositionExtract {
            timeline,
            start,
            duration: end - start,
        })
    }
}
