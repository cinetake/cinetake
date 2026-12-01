//! Explicit edit groups (E13) couple clips in addition to the sync groups of recordings.

use std::collections::{HashMap, HashSet};

use super::*;

impl Timeline {
    /// Places a clip on a track (see `insert_clip_single`). A clip with a recording's
    /// link joins its sync group on its clock (see [`Timeline::adopt_into_sync_group`]).
    pub fn insert_clip(&mut self, track: usize, clip: Clip) -> EditResult<ClipId> {
        self.guarded(&[], |next| {
            let id = next.insert_clip_single(track, clip)?;
            next.adopt_into_sync_group(id);
            Ok(id)
        })
    }

    pub fn set_magnetic(&mut self, track: usize, magnetic: bool) -> EditResult<()> {
        self.guarded(&[], |next| next.set_magnetic_single(track, magnetic))
    }

    /// Paste remains atomic when magnetic insertion would separate either copied
    /// members or an existing edit group on the destination tracks. The copies of a
    /// sync group form one of their own and start together again where packing placed
    /// one of them.
    pub fn paste(
        &mut self,
        content: &ClipboardContent,
        at: Time,
        base_track: usize,
    ) -> EditResult<Vec<ClipId>> {
        let copies_links = content.clips.iter().any(|(_, clip)| {
            clip.edit_link.is_some() || clip.link.is_some() || clip.sync_group.is_some()
        });
        if !copies_links {
            let mut next = self.clone();
            let created = next.guarded(&[], |timeline| {
                timeline.paste_single(content, at, base_track)
            })?;
            next.remap_pasted_track_sources(content, &created)?;
            *self = next;
            return Ok(created);
        }
        // A recording copied into a timeline without one is followed here too.
        let mut next = self.clone();
        let created = next.paste_single(content, at, base_track)?;
        let mut offsets = HashMap::new();
        for ((_, source), id) in content.clips.iter().zip(&created) {
            let Some(link) = source.edit_link else {
                continue;
            };
            let delta = next.clip(*id).unwrap().start - source.start;
            if offsets
                .insert(link, delta)
                .is_some_and(|prior| prior != delta)
            {
                return Err(EditError::Overlap);
            }
        }
        next.realign_pasted(content, &created, at)?;
        next.follow_recordings(self, &[])?;
        self.check_preserved_link_offsets(&next)?;
        // A lone copy of a member forms no group.
        next.settle_sync_groups();
        next.remap_pasted_track_sources(content, &created)?;
        *self = next;
        Ok(created)
    }

    /// Range commands may not edit only one side of an explicit link boundary.
    pub(super) fn check_linked_tracks(
        &self,
        tracks: &[usize],
        from: Time,
        until: Option<Time>,
    ) -> EditResult<()> {
        let touched: HashSet<_> = tracks
            .iter()
            .filter_map(|index| self.tracks.get(*index))
            .filter(|track| !track.locked)
            // A lift keeps later clips in place, except on a track that packs the gap.
            .flat_map(|track| {
                track
                    .clips
                    .iter()
                    .filter(move |clip| track.magnetic || until.is_none_or(|end| clip.start < end))
            })
            .filter(|clip| clip.end() > from)
            .filter_map(|clip| clip.edit_link)
            .collect();
        for (index, track) in self.tracks.iter().enumerate() {
            if track
                .clips
                .iter()
                .any(|clip| clip.edit_link.is_some_and(|link| touched.contains(&link)))
            {
                if track.locked {
                    return Err(EditError::Locked);
                }
                if !tracks.contains(&index) {
                    return Err(EditError::InvalidTime);
                }
            }
        }
        Ok(())
    }

    pub fn set_speed(
        &mut self,
        ids: &[ClipId],
        speed: Speed,
        grid: Option<FrameRate>,
    ) -> EditResult<()> {
        let ids = self.edit_linked_ids(ids);
        self.guarded(&ids, |next| next.set_speed_single(&ids, speed, grid))
    }

    pub fn retime_edge(&mut self, ids: &[ClipId], edge: Edge, time: Time) -> EditResult<Time> {
        let edited = self.edit_linked_ids(ids);
        self.guarded(&edited, |next| next.retime_edge_single(ids, edge, time))
    }

    pub(super) fn has_any_edit_links(&self) -> bool {
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| clip.edit_link.is_some())
    }

    /// Expands only explicit edit groups in this timeline, including locked members.
    /// Callers must never silently drop a locked partner from a coupled operation.
    /// `ids` come first (once each), then their partners in timeline order.
    pub fn edit_linked_ids(&self, ids: &[ClipId]) -> Vec<ClipId> {
        let mut seen: HashSet<ClipId> = HashSet::with_capacity(ids.len());
        let mut result: Vec<ClipId> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
        let clips = || self.tracks.iter().flat_map(|track| &track.clips);
        let links: HashSet<EditLinkId> = clips()
            .filter(|clip| seen.contains(&clip.id))
            .filter_map(|clip| clip.edit_link)
            .collect();
        if links.is_empty() {
            return result;
        }
        for clip in clips() {
            if clip.edit_link.is_some_and(|link| links.contains(&link)) && seen.insert(clip.id) {
                result.push(clip.id);
            }
        }
        result
    }

    pub fn link_clips(&mut self, ids: &[ClipId]) -> EditResult<EditLinkId> {
        let ids = self.edit_linked_ids(ids);
        self.check_unlocked(&ids)?;
        if ids.len() < 2 {
            return Err(EditError::Nothing);
        }
        if let Some(link) = self.clip(ids[0]).and_then(|clip| clip.edit_link)
            && ids
                .iter()
                .all(|id| self.clip(*id).unwrap().edit_link == Some(link))
        {
            return Ok(link);
        }
        let link = EditLinkId(self.next_id());
        for id in ids {
            let clip = self.clip_mut(id).unwrap();
            clip.edit_link = Some(link);
            clip.auto_sync_disabled = false;
        }
        Ok(link)
    }

    /// Explicitly independent clips must not rejoin through the same-media fallback, and
    /// leave their sync groups (a group left with one member is none).
    pub fn unlink_clips(&mut self, ids: &[ClipId]) -> EditResult<()> {
        let ids = self.edit_linked_ids(ids);
        self.check_unlocked(&ids)?;
        if ids.is_empty() {
            return Err(EditError::Nothing);
        }
        for id in ids {
            let clip = self.clip_mut(id).unwrap();
            clip.edit_link = None;
            clip.sync_group = None;
            clip.auto_sync_disabled = true;
        }
        self.settle_sync_groups();
        Ok(())
    }

    pub(super) fn has_edit_links(&self, ids: &[ClipId]) -> bool {
        if !self.has_any_edit_links() {
            return false;
        }
        let ids: HashSet<ClipId> = ids.iter().copied().collect();
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| clip.edit_link.is_some() && ids.contains(&clip.id))
    }

    /// Keeps explicit partners together, including when magnetic packing intervenes.
    /// The other parts of a recording move along (see [`Timeline::edit_group_ids`]) and
    /// follow a part that packing placed elsewhere; recordings swap places on a
    /// magnetic track as single clips do (see [`Timeline::move_behind_packed`]).
    pub fn move_clips(
        &mut self,
        ids: &[ClipId],
        delta: Time,
        track_delta: isize,
    ) -> EditResult<()> {
        let ids = self.edit_group_ids(ids);
        let explicit = self.has_edit_links(&ids);
        if !explicit && let Some(followers) = self.packed_followers(&ids, track_delta) {
            return self.move_behind_packed(&ids, &followers, delta, track_delta);
        }
        // Where explicitly linked clips must end up: packing may not move them.
        let starts = |timeline: &Self| -> HashMap<ClipId, Time> {
            let positions = timeline.positions();
            ids.iter()
                .filter_map(|id| {
                    let (track, index) = positions.get(id)?;
                    Some((*id, timeline.tracks[*track].clips[*index].start))
                })
                .collect()
        };
        let targets = if explicit {
            starts(self)
        } else {
            HashMap::new()
        };
        self.guarded(&ids, |next| {
            next.move_clips_single(&ids, delta, track_delta)?;
            if explicit
                && starts(next)
                    .iter()
                    .any(|(id, start)| targets.get(id).is_some_and(|old| *old + delta != *start))
            {
                return Err(EditError::Overlap);
            }
            Ok(())
        })
    }

    pub fn trim_start(&mut self, id: ClipId, time: Time) -> EditResult<Time> {
        self.trim_linked(id, Edge::Start, time)
    }

    pub fn trim_end(&mut self, id: ClipId, time: Time) -> EditResult<Time> {
        self.trim_linked(id, Edge::End, time)
    }

    /// Applies the same edge delta to every member, or changes nothing. Ordinary
    /// unlinked trims retain their established clamping behavior. The parts of a
    /// recording are trimmed together: one new start for all, and one new end for every
    /// part whose media reaches it (see [`Timeline::edit_group_ids`]); with an explicit
    /// edit link among them, the same delta for all of them.
    pub fn trim_linked(&mut self, id: ClipId, edge: Edge, time: Time) -> EditResult<Time> {
        let ids = self.edit_group_ids(&[id]);
        self.check_unlocked(&ids)?;
        let edge_of = |timeline: &Self| {
            let clip = timeline.clip(id).expect("trimmed, not removed");
            match edge {
                Edge::Start => clip.start,
                Edge::End => clip.end(),
            }
        };
        if ids.len() == 1 {
            return self.guarded(&ids, |next| match edge {
                Edge::Start => next.trim_start_single(id, time),
                Edge::End => next.trim_end_single(id, time),
            });
        }
        if !self.has_edit_links(&ids) {
            self.guarded(&ids, |next| next.trim_recording(&ids, id, edge, time))?;
            return Ok(edge_of(self));
        }
        let first = self.clip(id).unwrap();
        let delta = time
            - match edge {
                Edge::Start => first.start,
                Edge::End => first.end(),
            };
        if delta == Time::ZERO {
            return Ok(time);
        }
        let mut next = self.clone();
        let captions = std::mem::take(&mut next.captions);
        for member in &ids {
            let before = self.clip(*member).unwrap();
            let target = match edge {
                Edge::Start => before.start,
                Edge::End => before.end(),
            } + delta;
            match edge {
                Edge::Start => {
                    next.trim_start_single(*member, target)?;
                }
                Edge::End => {
                    next.trim_end_single(*member, target)?;
                }
            }
            let after = next.clip(*member).unwrap();
            let applied = match edge {
                Edge::Start => before.duration - after.duration,
                Edge::End => after.duration - before.duration,
            };
            if applied != delta {
                return Err(EditError::SourceTooShort);
            }
        }
        self.check_preserved_link_offsets(&next)?;
        next.captions = captions;
        next.sync_caption_tracks(self.caption_tracks());
        next.follow_recordings(self, &ids)?;
        next.settle_sync_groups();
        let result = match edge {
            Edge::Start => next.clip(id).unwrap().start,
            Edge::End => next.clip(id).unwrap().end(),
        };
        *self = next;
        Ok(result)
    }

    /// A cut creates independently editable left/right groups; recording links stay.
    pub(super) fn separate_edit_links_at(
        &mut self,
        time: Time,
        families: &[EditLinkId],
    ) -> Vec<EditLinkId> {
        let mut right_links = HashMap::new();
        let left: Vec<_> = self
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| c.start < time)
            .filter_map(|c| c.edit_link)
            .filter(|link| families.contains(link))
            .collect();
        let right: Vec<_> = self
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| c.start >= time && c.edit_link.is_some_and(|id| left.contains(&id)))
            .map(|c| (c.id, c.edit_link.unwrap()))
            .collect();
        for (id, old) in right {
            let new = *right_links
                .entry(old)
                .or_insert_with(|| EditLinkId(self.next_id()));
            self.clip_mut(id).unwrap().edit_link = Some(new);
        }
        right_links.into_values().collect()
    }

    /// Used after magnetic edits so unrelated surviving groups cannot drift apart.
    pub(super) fn check_preserved_link_offsets(&self, next: &Self) -> EditResult<()> {
        let mut deltas = HashMap::new();
        for before in self.tracks.iter().flat_map(|track| &track.clips) {
            let Some(link) = before.edit_link else {
                continue;
            };
            let Some(after) = next.clip(before.id).filter(|c| c.edit_link == Some(link)) else {
                continue;
            };
            let delta = after.start - before.start;
            if deltas
                .insert(link, delta)
                .is_some_and(|prior| prior != delta)
            {
                return Err(EditError::Overlap);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod source_sync_tests;
#[cfg(test)]
mod tests;
