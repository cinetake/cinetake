//! Exact simultaneous offsets for independently aligned edit/sync closures.
use std::collections::HashMap;

use super::*;

impl Timeline {
    /// Moves every listed clip by its own signed offset, without changing tracks.
    ///
    /// Each explicit edit-link and saved sync-group closure must be listed in full,
    /// including members on locked tracks, with one identical offset per closure.
    /// Recording provenance alone (`Clip::link`) does not couple these moves.
    /// Locked tracks fail with `Locked`; magnetic tracks, duplicate IDs, partial or
    /// inconsistent closures, occupied final positions, or transitions requiring
    /// adjustment fail with `Overlap`.
    /// Missing IDs fail with `NotFound`, empty input with `Nothing`, and invalid
    /// original timing or unrepresentable/negative destinations with `InvalidTime`.
    ///
    /// All destinations are checked together, so same-track swaps are allowed.
    /// Captions follow the original-to-final mapping once. A valid all-zero request
    /// leaves all content and allocation bookkeeping exactly unchanged.
    pub fn move_clips_with_deltas(&mut self, moves: &[(ClipId, Time)]) -> EditResult<()> {
        if moves.is_empty() {
            return Err(EditError::Nothing);
        }
        // Establish representable clocks before using end/offset helpers, and do
        // not turn a malformed source timeline into a successful no-op.
        self.validate().map_err(|_| EditError::InvalidTime)?;
        let positions = self.positions();
        let mut offsets = HashMap::with_capacity(moves.len());
        let mut starts = HashMap::with_capacity(moves.len());
        let mut links = HashMap::new();
        let mut groups = HashMap::new();
        for &(id, delta) in moves {
            if offsets.insert(id, delta).is_some() {
                return Err(EditError::Overlap);
            }
            let &(track_index, clip_index) = positions.get(&id).ok_or(EditError::NotFound)?;
            let track = &self.tracks[track_index];
            let clip = &track.clips[clip_index];
            if track.locked {
                return Err(EditError::Locked);
            }
            if track.magnetic {
                return Err(EditError::Overlap);
            }
            let start = clip
                .start
                .ticks()
                .checked_add(delta.ticks())
                .filter(|start| *start >= 0)
                .ok_or(EditError::InvalidTime)?;
            start
                .checked_add(clip.duration.ticks())
                .ok_or(EditError::InvalidTime)?;
            starts.insert(id, Time(start));
            if let Some(link) = clip.edit_link
                && links.insert(link, delta).is_some_and(|old| old != delta)
            {
                return Err(EditError::Overlap);
            }
            if let Some(group) = clip.sync_group
                && groups.insert(group, delta).is_some_and(|old| old != delta)
            {
                return Err(EditError::Overlap);
            }
        }
        // Unlike edit_group_ids, this admission includes locked saved-sync members.
        // Every supplied member contributes its links above; requiring every direct
        // neighbour is sufficient to require the complete transitive closure.
        for track in &self.tracks {
            for clip in &track.clips {
                let link = clip.edit_link.and_then(|link| links.get(&link));
                let group = clip.sync_group.and_then(|group| groups.get(&group));
                if link.is_none() && group.is_none() {
                    continue;
                }
                if track.locked {
                    return Err(EditError::Locked);
                }
                if track.magnetic {
                    return Err(EditError::Overlap);
                }
                let offset = offsets.get(&clip.id).ok_or(EditError::Overlap)?;
                if link.is_some_and(|expected| expected != offset)
                    || group.is_some_and(|expected| expected != offset)
                {
                    return Err(EditError::Overlap);
                }
            }
        }
        if moves.iter().all(|(_, delta)| *delta == Time::ZERO) {
            return Ok(());
        }
        let mut next = self.clone();
        for track in &mut next.tracks {
            let mut changed = false;
            for clip in &mut track.clips {
                if let Some(&start) = starts.get(&clip.id) {
                    changed |= clip.start != start;
                    clip.start = start;
                }
            }
            if changed {
                track.sort();
                if track
                    .clips
                    .windows(2)
                    .any(|pair| pair[1].start < pair[0].end())
                {
                    return Err(EditError::Overlap);
                }
                let transitions: Vec<_> = track.clips.iter().map(|clip| clip.transitions).collect();
                track.fit_transitions();
                if track
                    .clips
                    .iter()
                    .zip(transitions)
                    .any(|(clip, before)| clip.transitions != before)
                {
                    return Err(EditError::Overlap);
                }
            }
        }
        // Complete closures need no follower movement or group settlement: retain
        // even a saved singleton group ID, rather than changing unrelated identity.
        self.check_preserved_link_offsets(&next)?;
        next.validate().map_err(|_| EditError::InvalidTime)?;
        next.sync_caption_tracks(self.caption_tracks());
        next.validate().map_err(|_| EditError::InvalidTime)?;
        *self = next;
        Ok(())
    }
}
