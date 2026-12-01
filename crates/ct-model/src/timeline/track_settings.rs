//! Per-track display metadata, independent of clip timing and rendering.

use super::{ClipSource, Timeline, Track};

impl Track {
    pub const DEFAULT_HEIGHT: u16 = 58;
    pub const MAX_HEIGHT: u16 = 240;

    pub fn display_height(&self) -> f32 {
        self.height
            .unwrap_or(Self::DEFAULT_HEIGHT)
            .clamp(Self::DEFAULT_HEIGHT, Self::MAX_HEIGHT) as f32
    }

    pub fn set_display_height(&mut self, height: u16) {
        let height = height.clamp(Self::DEFAULT_HEIGHT, Self::MAX_HEIGHT);
        self.height = (height != Self::DEFAULT_HEIGHT).then_some(height);
    }
}

impl Timeline {
    pub fn has_track_heights(&self) -> bool {
        self.tracks.iter().any(|track| {
            track.height.is_some() || track.clips.iter().any(|clip| {
                matches!(&clip.source, ClipSource::Group(group) if group.timeline.has_track_heights())
            })
        })
    }
}
