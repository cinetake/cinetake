//! Requested-row direct metadata; no nested IDs, source lookup or normalization.
use super::{ClipGroupInfo, MediaNullable, U64, timeline_end};
use ct_model::{Clip, ClipSource};

pub(super) fn inspect(clip: &Clip) -> ClipGroupInfo {
    match &clip.source {
        ClipSource::Group(group) => ClipGroupInfo::Group {
            track_count: U64(group.timeline.tracks.len() as u64),
            clip_count: U64(group
                .timeline
                .tracks
                .iter()
                .map(|track| track.clips.len() as u64)
                .sum()),
            canvas_override: group
                .canvas
                .map_or(MediaNullable::None, MediaNullable::Value),
            timeline_end: timeline_end::inspect(&group.timeline),
        },
        _ => ClipGroupInfo::NotGroup {},
    }
}

#[cfg(test)]
#[path = "clip_group/tests.rs"]
mod tests;
