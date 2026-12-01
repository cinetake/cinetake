//! The parts of a recording are edited as one (SPEC R11 with E5).
//!
//! A recording is placed as one clip per source: the screen picture, each recorded
//! sound and the webcam picture, on tracks of their own, starting together at the same
//! source time, sharing the recording's [`Clip::link`] and one saved sync group
//! ([`Clip::sync_group`], see the `sync_groups` module). Clip edits treat a group as
//! one:
//!
//! - cutting, deleting, ripple deleting, moving, trimming, copying and duplicating one
//!   part act on all of them ([`Timeline::edit_group_ids`]), and speed changes take
//!   them along ([`Timeline::linked_partners`]);
//! - an edit that moves parts on their tracks without the others (ripple, magnetic
//!   packing, a magnetic track keeping the start of a trimmed part) carries the others
//!   along, or changes nothing when they have no room ([`Timeline::follow_recordings`]);
//!   a recording dragged along a magnetic track goes where packing puts its part there.
//!
//! The guard here keeps every group on one clock: what an edit leaves on another clock
//! leaves its group with that edit ([`Timeline::guarded`]).
//!
//! Selection keeps single parts, so the single-clip tools (properties, canvas handles,
//! crop, cursor editing, motion paths, freeze regions) stay available on each picture.
//! Unlink takes a part out of its recording, and an explicit edit link (E13) couples
//! clips in addition. Parts on locked tracks stay as they are, as for speed changes, and
//! a part on a locked track takes no other part along.

use std::collections::{HashMap, HashSet};

use super::*;

mod holds;

/// Whether `other` is a track of the same kind as `track`: named alike (the editor
/// names the tracks it creates for recordings after their parts, and creates another
/// one of a name where the first has no room) and set alike, so a part plays and shows
/// the same on either.
fn same_kind(track: &Track, other: &Track) -> bool {
    track.name.is_some()
        && other.name == track.name
        && other.hidden == track.hidden
        && other.muted == track.muted
        && other.volume == track.volume
        && other.ducking == track.ducking
}

impl Timeline {
    /// The parts of every recording with a clip among `ids` that can change speed but
    /// does not `fit` the new one (too little media left to play at it): a speed change
    /// leaves those recordings as they are, so their parts stay on one clock.
    pub(super) fn recordings_without_room(
        &self,
        ids: &[ClipId],
        fits: impl Fn(&Clip) -> bool,
    ) -> HashSet<ClipId> {
        let groups = self.sync_groups();
        if groups.is_empty() {
            return HashSet::new();
        }
        let ids: HashSet<ClipId> = ids.iter().copied().collect();
        let positions = self.positions();
        let unfit = |id: &ClipId| {
            ids.contains(id)
                && positions.get(id).is_some_and(|(track, index)| {
                    let clip = &self.tracks[*track].clips[*index];
                    clip.can_change_speed() && !fits(clip)
                })
        };
        groups
            .into_iter()
            .filter(|group| group.iter().any(unfit))
            .flatten()
            .collect()
    }

    /// Indexes coupled sounds that play sound only, on unlocked tracks that are not
    /// magnetic (which cannot hold a gap): Freeze Frame and Hold Frame pause them with
    /// the pictures. They are the members of the pictures' sync groups (also from a file
    /// of their own) and the sounds explicitly linked (E13) to a picture that play its
    /// file or share its recording link, on its clock (as a member of its sync group
    /// would be), and belong to no sync group or to the picture's (a part coupled back
    /// to its recording with Link, a sound detached from a linked picture). A sound
    /// linked to a picture on another clock, or a member of another group, plays on with
    /// its own clock and group: a recording linked to an inset of its file, or to its
    /// other half.
    pub(super) fn paused_sounds_index(&self) -> PausedSounds {
        let groups = self.sync_groups();
        let positions = self.positions();
        let mut group_of = HashMap::new();
        let mut sounds = Vec::with_capacity(groups.len());
        for (index, group) in groups.into_iter().enumerate() {
            group_of.extend(group.iter().map(|id| (*id, index)));
            sounds.push(
                group
                    .into_iter()
                    .filter(|id| {
                        positions.get(id).is_some_and(|(track, index)| {
                            let track = &self.tracks[*track];
                            !track.magnetic && !track.clips[*index].source.has_video()
                        })
                    })
                    .collect(),
            );
        }
        let mut coupled = HashMap::new();
        let mut linked_sounds: HashMap<EditLinkId, Vec<Coupling>> = HashMap::new();
        for track in &self.tracks {
            for clip in &track.clips {
                let Some(edit_link) = clip.edit_link else {
                    continue;
                };
                let coupling = Coupling {
                    id: clip.id,
                    edit_link,
                    media: clip.source.media_id(),
                    link: clip.link,
                    clock: sync_groups::clock(clip),
                    sync_group: clip.sync_group,
                };
                if !track.locked && !track.magnetic && !clip.source.has_video() {
                    linked_sounds.entry(edit_link).or_default().push(coupling);
                }
                coupled.insert(clip.id, coupling);
            }
        }
        PausedSounds {
            group_of,
            sounds,
            coupled,
            linked_sounds,
        }
    }

    /// Where each clip is: (track, index).
    pub(super) fn positions(&self) -> HashMap<ClipId, (usize, usize)> {
        self.tracks
            .iter()
            .enumerate()
            .flat_map(|(track, t)| {
                t.clips
                    .iter()
                    .enumerate()
                    .map(move |(index, clip)| (clip.id, (track, index)))
            })
            .collect()
    }

    /// Runs `edit` on a copy of the timeline and keeps the result only when explicit
    /// edit links keep their offsets ([`Timeline::check_preserved_link_offsets`]) and
    /// every recording plays in sync again ([`Timeline::follow_recordings`]). Members
    /// the edit left on another clock then leave their sync groups
    /// ([`Timeline::settle_sync_groups`]). `edited`: the clips `edit` acts on.
    pub(super) fn guarded<T>(
        &mut self,
        edited: &[ClipId],
        edit: impl FnOnce(&mut Self) -> EditResult<T>,
    ) -> EditResult<T> {
        let links = self.has_any_edit_links();
        // Without groups, only the insertion rule makes some, on one clock.
        if !links && !self.has_sync_groups() {
            return edit(self);
        }
        let groups = self.sync_groups();
        let mut next = self.clone();
        let result = edit(&mut next)?;
        next.follow_groups(self, &groups, edited)?;
        if links {
            self.check_preserved_link_offsets(&next)?;
        }
        next.settle_sync_groups();
        *self = next;
        Ok(result)
    }

    /// [`Timeline::guarded`] for the edits that insert time on all tracks (Freeze Frame,
    /// Hold Frame, a still's length), which act on no recording in part: recordings that
    /// the inserted time moves in part follow, and when the parts of a recording that
    /// stay in place no longer play in sync (a part on a magnetic track that takes no
    /// time where the others lose a head shorter than a clip may be), nothing changes
    /// (`Overlap`). Parts that a freeze cuts off a recording leave it in sync: what is
    /// left of the recording keeps its clips.
    pub(super) fn guarded_in_sync<T>(
        &mut self,
        edit: impl FnOnce(&mut Self) -> EditResult<T>,
    ) -> EditResult<T> {
        let groups = self.sync_groups();
        if groups.is_empty() {
            return self.guarded(&[], edit);
        }
        let mut next = self.clone();
        let result = next.guarded(&[], edit)?;
        if !next.play_in_sync(&groups) {
            return Err(EditError::Overlap);
        }
        *self = next;
        Ok(result)
    }

    /// Whether the clips of each of `groups` that are still there start together at the
    /// same media time and speed.
    fn play_in_sync(&self, groups: &[Vec<ClipId>]) -> bool {
        let positions = self.positions();
        groups.iter().all(|group| {
            let mut clocks = group.iter().filter_map(|id| {
                let (track, index) = positions.get(id)?;
                let clip = &self.tracks[*track].clips[*index];
                Some((clip.start, clip.source_in, clip.speed))
            });
            let first = clocks.next();
            clocks.all(|clock| Some(clock) == first)
        })
    }

    /// Puts the parts of each recording that played in sync in `before` back on one
    /// start after an edit moved some of them on their tracks without the others:
    /// ripple, magnetic packing, or a magnetic track keeping the start of a trimmed
    /// part. Recordings that the edit acted on only in part (`edited` holds some of
    /// their parts, as when a caller retimes one part alone) are left as they are.
    pub(super) fn follow_recordings(
        &mut self,
        before: &Timeline,
        edited: &[ClipId],
    ) -> EditResult<()> {
        self.follow_groups(before, &before.sync_groups(), edited)
    }

    /// [`Timeline::follow_recordings`] with the sync groups of `before`.
    pub(super) fn follow_groups(
        &mut self,
        before: &Timeline,
        groups: &[Vec<ClipId>],
        edited: &[ClipId],
    ) -> EditResult<()> {
        self.follow_groups_with(before, groups, edited, Vec::new())
    }

    /// [`Timeline::follow_groups`], putting the lifted clips `extra` (with their new
    /// starts) back together with the parts that follow.
    fn follow_groups_with(
        &mut self,
        before: &Timeline,
        groups: &[Vec<ClipId>],
        edited: &[ClipId],
        extra: Vec<(usize, Clip)>,
    ) -> EditResult<()> {
        if groups.is_empty() && extra.is_empty() {
            return Ok(());
        }
        let edited: HashSet<ClipId> = edited.iter().copied().collect();
        let groups: Vec<Vec<ClipId>> = groups
            .iter()
            .filter(|group| {
                let touched = group.iter().filter(|id| edited.contains(id)).count();
                touched == 0 || touched == group.len()
            })
            .cloned()
            .collect();
        let positions = before.positions();
        let starts: HashMap<ClipId, Time> = groups
            .iter()
            .flatten()
            .filter_map(|id| {
                let (track, index) = positions.get(id)?;
                Some((*id, before.tracks[*track].clips[*index].start))
            })
            .collect();
        let moved = |clip: &Clip| starts.get(&clip.id).is_some_and(|old| *old != clip.start);
        self.realign_with(&groups, moved, extra)
    }

    /// Moves the parts of each group in `groups` that no longer start with the others
    /// to the start of the group's leader: a part on a magnetic track (where packing
    /// put it), else the part on the lowest track among those that `moved`. Parts that
    /// were removed, or no longer play the same media time at the same speed, are left
    /// out. The parts go back on their tracks, or on a track of the same kind where
    /// theirs has no room (see [`Timeline::put_back`]). Fails with `Overlap` when a part
    /// has no room or parts on magnetic tracks disagree; the caller then discards the
    /// edit.
    fn realign(&mut self, groups: &[Vec<ClipId>], moved: impl Fn(&Clip) -> bool) -> EditResult<()> {
        self.realign_with(groups, moved, Vec::new())
    }

    /// [`Timeline::realign`], putting the lifted clips `extra` (with their new starts)
    /// back together with the parts that follow.
    fn realign_with(
        &mut self,
        groups: &[Vec<ClipId>],
        moved: impl Fn(&Clip) -> bool,
        extra: Vec<(usize, Clip)>,
    ) -> EditResult<()> {
        let positions = self.positions();
        let mut moves: HashMap<ClipId, Time> = HashMap::new();
        for group in groups {
            let parts: Vec<(usize, &Clip)> = group
                .iter()
                .filter_map(|id| {
                    let (track, index) = *positions.get(id)?;
                    Some((track, &self.tracks[track].clips[index]))
                })
                .collect();
            let Some((_, first)) = parts.first() else {
                continue;
            };
            if parts.len() < 2
                || parts.iter().all(|(_, c)| c.start == first.start)
                || parts
                    .iter()
                    .any(|(_, c)| c.source_in != first.source_in || c.speed != first.speed)
            {
                continue;
            }
            let packed: Vec<Time> = parts
                .iter()
                .filter(|(track, _)| self.tracks[*track].magnetic)
                .map(|(_, c)| c.start)
                .collect();
            let lead = match packed.first() {
                Some(start) if packed.iter().any(|other| other != start) => {
                    return Err(EditError::Overlap);
                }
                Some(start) => *start,
                None => match parts
                    .iter()
                    .filter(|(_, c)| moved(c))
                    .min_by_key(|(track, _)| *track)
                {
                    Some((_, c)) => c.start,
                    None => continue,
                },
            };
            moves.extend(
                parts
                    .iter()
                    .filter(|(_, c)| c.start != lead)
                    .map(|(_, c)| (c.id, lead)),
            );
        }
        if moves.is_empty() && extra.is_empty() {
            return Ok(());
        }
        let caption_tracks = self.caption_tracks();
        // Lift all of them first, so parts moving together never block each other.
        let mut lifted = self.lift(&moves.keys().copied().collect());
        for (_, clip) in &mut lifted {
            clip.start = moves[&clip.id];
        }
        lifted.extend(extra);
        self.put_back(lifted)?;
        self.sync_caption_tracks(caption_tracks);
        Ok(())
    }

    /// Takes the clips `ids` off their tracks: (track, clip) in timeline order.
    fn lift(&mut self, ids: &HashSet<ClipId>) -> Vec<(usize, Clip)> {
        let mut lifted = Vec::new();
        for (index, track) in self.tracks.iter_mut().enumerate() {
            if !track.clips.iter().any(|clip| ids.contains(&clip.id)) {
                continue;
            }
            let (gone, kept): (Vec<Clip>, Vec<Clip>) = std::mem::take(&mut track.clips)
                .into_iter()
                .partition(|clip| ids.contains(&clip.id));
            track.clips = kept;
            lifted.extend(gone.into_iter().map(|clip| (index, clip)));
        }
        lifted
    }

    /// Puts lifted clips back where they start now, each on its own track or, where that
    /// has no room, on the nearest track of the same kind (see [`same_kind`]): the
    /// editor places the webcams of recordings a frame longer than their screen on two
    /// "Camera" tracks by turns, so a webcam that follows its screen may find its own
    /// track taken by its neighbour's webcam and the other one free. The earliest clip
    /// goes first; when a later one finds no room, the earlier ones try their other
    /// tracks. Fails with `Overlap` when a clip starts before zero or finds no room; the
    /// caller then discards the edit.
    fn put_back(&mut self, mut clips: Vec<(usize, Clip)>) -> EditResult<()> {
        /// Placements tried before giving up (each clip has a few tracks to try).
        const TRIES: usize = 10_000;
        if clips.iter().any(|(_, clip)| clip.start < Time::ZERO) {
            return Err(EditError::Overlap);
        }
        // A longer follower can overflow at its new leader's start even though
        // both clips' original clocks and the leader's destination are valid.
        for (_, clip) in &clips {
            i64::try_from(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))
                .map_err(|_| EditError::InvalidTime)?;
        }
        clips.sort_by_key(|(track, clip)| (clip.start, *track));
        let choices: Vec<Vec<usize>> = clips
            .iter()
            .map(|(track, _)| self.tracks_for(*track))
            .collect();
        // Per track, the spans of the clips put there so far, in order: they start no
        // later than the clip to put, so only the last one may reach into it. The clips
        // left on a track are in order and never overlap, so their ends are in order.
        let mut taken: Vec<Vec<(Time, Time)>> = vec![Vec::new(); self.tracks.len()];
        let mut choice = vec![0; clips.len()];
        let (mut next, mut tries) = (0, 0);
        while next < clips.len() {
            let (start, end) = (clips[next].1.start, clips[next].1.end());
            let free = |track: usize| {
                let left = &self.tracks[track].clips;
                let after = left.partition_point(|clip| clip.end() <= start);
                left.get(after).is_none_or(|clip| clip.start >= end)
                    && taken[track].last().is_none_or(|(_, e)| *e <= start)
            };
            tries += 1;
            match (choice[next]..choices[next].len()).find(|c| free(choices[next][*c])) {
                Some(c) => {
                    choice[next] = c;
                    taken[choices[next][c]].push((start, end));
                    next += 1;
                    if let Some(first) = choice.get_mut(next) {
                        *first = 0;
                    }
                }
                None if next == 0 || tries > TRIES => return Err(EditError::Overlap),
                None => {
                    // The clip before tries its next track.
                    next -= 1;
                    taken[choices[next][choice[next]]].pop();
                    choice[next] += 1;
                }
            }
        }
        let mut touched = Vec::new();
        for (i, (_, clip)) in clips.into_iter().enumerate() {
            let track = choices[i][choice[i]];
            self.tracks[track].clips.push(clip);
            if !touched.contains(&track) {
                touched.push(track);
            }
        }
        for index in touched {
            self.tracks[index].normalize();
        }
        Ok(())
    }

    /// The tracks a part lifted from track `own` may go back to, in order: its own,
    /// then the unlocked tracks of the same kind that are not magnetic, nearest first.
    fn tracks_for(&self, own: usize) -> Vec<usize> {
        let mut tracks: Vec<usize> = (0..self.tracks.len())
            .filter(|index| {
                let track = &self.tracks[*index];
                *index != own
                    && !track.locked
                    && !track.magnetic
                    && same_kind(&self.tracks[own], track)
            })
            .collect();
        tracks.sort_by_key(|index| (index.abs_diff(own), *index));
        tracks.insert(0, own);
        tracks
    }

    /// The parts among `ids` (whole recordings, see [`Timeline::edit_group_ids`]) that
    /// follow a part of their recording that packing places on a magnetic track, when
    /// `ids` move `track_delta` tracks: the parts going to other tracks, of recordings
    /// with a part going to a magnetic one. `None` when there are none, or a part would
    /// leave the timeline (the move then fails as any other).
    pub(super) fn packed_followers(
        &self,
        ids: &[ClipId],
        track_delta: isize,
    ) -> Option<Vec<ClipId>> {
        if !self.tracks.iter().any(|track| track.magnetic) {
            return None;
        }
        let moving: HashSet<ClipId> = ids.iter().copied().collect();
        let positions = self.positions();
        let destination = |id: &ClipId| {
            let (track, _) = positions.get(id)?;
            let target = usize::try_from(*track as isize + track_delta).ok()?;
            self.tracks.get(target)
        };
        let mut followers = Vec::new();
        for group in self.sync_groups() {
            if !group.iter().all(|id| moving.contains(id)) {
                continue;
            }
            let tracks: Vec<&Track> = group.iter().map(destination).collect::<Option<_>>()?;
            if tracks.iter().any(|track| track.magnetic) {
                followers.extend(
                    group
                        .iter()
                        .zip(&tracks)
                        .filter(|(_, track)| !track.magnetic)
                        .map(|(id, _)| *id),
                );
            }
        }
        (!followers.is_empty()).then_some(followers)
    }

    /// Moves `ids` by `delta` and `track_delta` tracks like [`Timeline::move_clips`],
    /// except that `followers` (see [`Timeline::packed_followers`]) go to the start
    /// that packing gives the part of their recording on a magnetic track: they are
    /// lifted while the others move and the recordings packing moved follow, then put
    /// there. So recordings swap places on a magnetic track as single clips do. Fails,
    /// changing nothing, when a part has no room.
    pub(super) fn move_behind_packed(
        &mut self,
        ids: &[ClipId],
        followers: &[ClipId],
        delta: Time,
        track_delta: isize,
    ) -> EditResult<()> {
        self.check_unlocked(followers)?;
        let groups = self.sync_groups();
        let follow: HashSet<ClipId> = followers.iter().copied().collect();
        let mut next = self.clone();
        // Captions follow the clips once, from here to where they end up.
        let caption_tracks = next.caption_tracks();
        let captions = std::mem::take(&mut next.captions);
        let mut lifted = next.lift(&follow);
        for (track, _) in &mut lifted {
            *track = (*track as isize + track_delta) as usize;
            if next.tracks[*track].locked {
                return Err(EditError::Locked);
            }
        }
        let rest: Vec<ClipId> = ids
            .iter()
            .copied()
            .filter(|id| !follow.contains(id))
            .collect();
        next.move_clips_single(&rest, delta, track_delta)?;
        // Every follower goes to the start of its recording's packed part (following
        // other recordings moves no part on a magnetic track).
        let positions = next.positions();
        let mut leads: HashMap<ClipId, Time> = HashMap::new();
        for group in groups
            .iter()
            .filter(|group| group.iter().any(|id| follow.contains(id)))
        {
            let packed: Vec<Time> = group
                .iter()
                .filter_map(|id| positions.get(id))
                .filter(|(track, _)| next.tracks[*track].magnetic)
                .map(|(track, index)| next.tracks[*track].clips[*index].start)
                .collect();
            let Some(lead) = packed.first() else {
                return Err(EditError::Overlap);
            };
            if packed.iter().any(|start| start != lead) {
                return Err(EditError::Overlap);
            }
            leads.extend(group.iter().map(|id| (*id, *lead)));
        }
        for (_, clip) in &mut lifted {
            clip.start = leads[&clip.id];
        }
        // The recordings packing moved follow, and the followers go back with them.
        next.follow_groups_with(self, &groups, ids, lifted)?;
        next.captions = captions;
        next.sync_caption_tracks(caption_tracks);
        if self.has_any_edit_links() {
            self.check_preserved_link_offsets(&next)?;
        }
        next.settle_sync_groups();
        *self = next;
        Ok(())
    }

    /// After pasting `content` at `at` as `created` (in the same order): the copies of
    /// each sync group (which paste gave a group of their own) start together again
    /// where packing placed one of them.
    pub(super) fn realign_pasted(
        &mut self,
        content: &ClipboardContent,
        created: &[ClipId],
        at: Time,
    ) -> EditResult<()> {
        let positions = self.positions();
        let mut index: HashMap<SyncGroupId, usize> = HashMap::new();
        let mut groups: Vec<Vec<ClipId>> = Vec::new();
        for id in created {
            let Some(group) = positions
                .get(id)
                .and_then(|(track, index)| self.tracks[*track].clips[*index].sync_group)
            else {
                continue;
            };
            let i = *index.entry(group).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[i].push(*id);
        }
        groups.retain(|group| group.len() > 1);
        let starts: HashMap<ClipId, Time> = created
            .iter()
            .zip(&content.clips)
            .map(|(copy, (_, source))| (*copy, at + source.start))
            .collect();
        self.realign(&groups, |clip| {
            starts
                .get(&clip.id)
                .is_some_and(|start| *start != clip.start)
        })
    }

    /// Trims the parts `ids` of one recording, which play in sync, by dragging the
    /// `edge` of part `id` to `time` (see [`Timeline::trim_linked`]). They start
    /// together, so they get one new start, limited by every part. Their end goes to
    /// `time` too, limited by the neighbours of all parts; a part whose media ends
    /// before keeps playing to its end. Lengthening shortens no part and shortening
    /// lengthens none, so a webcam file a frame longer than the screen keeps its frame,
    /// and an end dragged to where it is changes nothing. Returns the dragged edge's new
    /// time (before magnetic tracks are followed).
    pub(super) fn trim_recording(
        &mut self,
        ids: &[ClipId],
        id: ClipId,
        edge: Edge,
        time: Time,
    ) -> EditResult<Time> {
        let parts: Vec<(ClipRef, Clip)> = ids
            .iter()
            .map(|id| {
                let r = self.find(*id).ok_or(EditError::NotFound)?;
                Ok((r, self.tracks[r.track].clips[r.index].clone()))
            })
            .collect::<EditResult<_>>()?;
        let dragged = self.clip(id).ok_or(EditError::NotFound)?.clone();
        let media_end = |clip: &Clip| {
            clip.max_duration()
                .map_or(Time::MAX, |max| clip.start + max)
        };
        let caption_tracks = self.caption_tracks();
        let captions = std::mem::take(&mut self.captions);
        match edge {
            Edge::Start => {
                // One clock: the media before the start is the same for every part.
                let mut lower = dragged
                    .media_before()
                    .map_or(Time(i64::MIN / 2), |before| dragged.start - before);
                let mut upper = Time::MAX;
                for (r, clip) in &parts {
                    let track = &self.tracks[r.track];
                    if !track.magnetic {
                        let previous = r
                            .index
                            .checked_sub(1)
                            .map_or(Time::ZERO, |i| track.clips[i].end());
                        lower = lower.max(previous);
                    }
                    upper = upper.min(clip.end() - MIN_CLIP_DURATION);
                }
                let start = time.max(lower).min(upper);
                for (_, clip) in &parts {
                    self.trim_start_single(clip.id, start)?;
                }
            }
            Edge::End if time == dragged.end() => {}
            Edge::End => {
                let lengthen = time > dragged.end();
                let mut end = time;
                if lengthen {
                    for (r, clip) in &parts {
                        let track = &self.tracks[r.track];
                        if let Some(next) = track.clips.get(r.index + 1)
                            && !track.magnetic
                            && next.start < media_end(clip).min(time)
                        {
                            end = end.min(next.start.max(clip.end()));
                        }
                    }
                } else {
                    end = end.max(dragged.start + MIN_CLIP_DURATION);
                }
                for (_, clip) in &parts {
                    let target = if lengthen {
                        clip.end().max(end.min(media_end(clip)))
                    } else {
                        clip.end().min(end)
                    };
                    if target != clip.end() {
                        self.trim_end_single(clip.id, target)?;
                    }
                }
            }
        }
        self.captions = captions;
        self.sync_caption_tracks(caption_tracks);
        let clip = self.clip(id).expect("trimmed above");
        Ok(match edge {
            Edge::Start => clip.start,
            Edge::End => clip.end(),
        })
    }
}

/// The sounds [`Timeline::paused_sounds_index`] pauses: per sync group, and per explicit edit
/// link.
pub(super) struct PausedSounds {
    /// The sync group (index into `sounds`) of each member on an unlocked track.
    group_of: HashMap<ClipId, usize>,
    sounds: Vec<Vec<ClipId>>,
    /// Every clip with an explicit edit link.
    coupled: HashMap<ClipId, Coupling>,
    /// The sounds with an explicit edit link on unlocked tracks that are not magnetic,
    /// per link.
    linked_sounds: HashMap<EditLinkId, Vec<Coupling>>,
}

/// What couples a clip with an explicit edit link to the pictures of its link.
#[derive(Clone, Copy)]
struct Coupling {
    id: ClipId,
    edit_link: EditLinkId,
    media: Option<MediaId>,
    link: Option<LinkId>,
    clock: sync_groups::Clock,
    sync_group: Option<SyncGroupId>,
}

impl PausedSounds {
    /// The sounds of the sync groups of `ids` and the sounds explicitly linked to one of
    /// `ids` that play its file or share its recording link on its clock, in no sync
    /// group or in its own (see [`Timeline::paused_sounds_index`]), each once.
    pub(super) fn of(&self, ids: &[ClipId]) -> Vec<ClipId> {
        let mut groups: Vec<usize> = ids
            .iter()
            .filter_map(|id| self.group_of.get(id).copied())
            .collect();
        groups.sort_unstable();
        groups.dedup();
        let mut seen = HashSet::new();
        let grouped = groups
            .into_iter()
            .flat_map(|group| self.sounds[group].iter().copied());
        let linked = ids
            .iter()
            .filter_map(|id| self.coupled.get(id))
            .flat_map(|picture| {
                self.linked_sounds
                    .get(&picture.edit_link)
                    .into_iter()
                    .flatten()
                    .filter(move |sound| {
                        sound.id != picture.id
                            && ((sound.media.is_some() && sound.media == picture.media)
                                || (sound.link.is_some() && sound.link == picture.link))
                            && sound.clock == picture.clock
                            && (sound.sync_group.is_none()
                                || sound.sync_group == picture.sync_group)
                    })
                    .map(|sound| sound.id)
            });
        grouped
            .chain(linked)
            .filter(|id| seen.insert(*id))
            .collect()
    }
}

#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;
