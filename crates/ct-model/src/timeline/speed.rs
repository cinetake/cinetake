//! Clip speed, stills (freeze frames and held frames) and the operations that insert
//! time on all tracks.
//!
//! A still is an ordinary media clip at [`Speed::STILL`]: it shows the frame at its
//! `source_in` for its whole length, has no sound and a constant transform. Freeze
//! Frame, Hold First/Last Frame and edge drags past the media's end create them.
//!
//! Every operation here works on a copy of the timeline and replaces it only when it
//! succeeds, so a failed edit changes nothing.

use std::collections::{HashMap, HashSet};

use super::*;

impl Clip {
    /// Whether the clip shows the same thing however long it is: annotations, colors,
    /// backgrounds, pictures and stills. Inserting time over them stretches them.
    pub(super) fn is_static(&self) -> bool {
        !self.can_change_speed()
    }

    /// A still of media frame `frame` from `start`, `duration` long, looking like this
    /// clip at timeline time `at` (its transform baked there): silent, effects and the
    /// recorded cursor kept (drawn frozen at that moment), no transitions, default audio
    /// settings, no name, no sync group (the caller decides).
    fn still(&self, frame: Time, at: Time, start: Time, duration: Time) -> Clip {
        let mut still = self.clone();
        still.id = ClipId(0);
        still.start = start;
        still.duration = duration;
        still.speed = Speed::STILL;
        still.source_in = frame;
        if let ClipSource::Media { audio_stream, .. } = &mut still.source {
            *audio_stream = None;
        }
        still.transform = self.transform.baked_at(at - self.start);
        if let ClipSource::Annotation(annotation) = &mut still.source {
            **annotation = annotation.baked_at(at - self.start);
        }
        still.transitions = EdgeTransitions::default();
        still.audio = AudioProps::default();
        still.name = None;
        still.sync_group = None;
        still
    }

    /// Takes the transition at `edge` away from this clip and gives it to `still`,
    /// which holds the frame at that edge (a fade-out then goes over the held frame).
    fn hand_over_transition(&mut self, still: &mut Clip, edge: Edge) {
        match edge {
            Edge::Start => still.transitions.start = self.transitions.start.take(),
            Edge::End => still.transitions.end = self.transitions.end.take(),
        }
    }

    /// Moves the keyframes along with time inserted at clip-relative time `at`
    /// (`delta > 0`: those at or after it move by `delta`) or removed before it
    /// (`delta < 0`: those at or after `at` move back by `−delta`, and those in the
    /// removed time go; a curve with keyframes there is cut, so it shows what it
    /// showed before and from `at` on, see [`Animatable::cut_out`]).
    fn shift_animations(&mut self, at: Time, delta: Time) {
        self.transform.prepare_motion_shift(at, delta);
        if let ClipSource::Annotation(annotation) = &mut self.source {
            annotation.prepare_time_shift(at, delta);
        }
        let gone = at + delta.min(Time::ZERO);
        self.transform.cut_out(gone, at);
        self.audio.volume.cut_out(gone, at);
        if let ClipSource::Annotation(annotation) = &mut self.source {
            annotation.cut_out(gone, at);
        }
        let map = |t: Time| {
            if t >= at { t + delta } else { t.min(gone) }
        };
        // Static sources have an editable clock, unlike recorded media. Their
        // attached points follow the same inserted/removed moments as keyframes.
        if !self.is_still() {
            self.markers.retain(|marker| {
                let local = marker.source_time - self.source_in;
                !(gone <= local && local < at)
            });
            for marker in &mut self.markers {
                marker.source_time = self.source_in + map(marker.source_time - self.source_in);
            }
        }
        self.transform.map_times(map);
        self.audio.volume.map_times(map);
        if let ClipSource::Annotation(annotation) = &mut self.source {
            annotation.map_times(map);
        }
    }
}

/// Timeline length that plays `clip`'s media range at `speed` (see
/// [`Timeline::set_speed`]); `None` when not even the shortest clip fits into the
/// media at that speed.
fn retimed_duration(clip: &Clip, speed: Speed, grid: Option<FrameRate>) -> Option<Time> {
    let room = clip
        .source_len
        .and_then(|len| speed.max_timeline_len(len - clip.source_in))
        .unwrap_or(Time::MAX);
    let span = Time(i64::try_from(clip.speed.source_len_wide(clip.duration)).ok()?);
    let natural = speed.checked_timeline_len(span)?.min(room);
    let target = clip.start.checked_add(natural)?;
    let duration = match grid {
        None => natural,
        Some(rate) => {
            let start = clip.start;
            // At least one frame: up to the first frame boundary after the start.
            check_frame_grid(rate, start).ok()?;
            check_frame_grid(rate, target).ok()?;
            let first = rate.time_of_frame(rate.frame_at(start) + 1);
            let mut end = rate.snap_nearest(target).max(first);
            while end - start > room && end > first {
                end = rate.time_of_frame(rate.frame_at(end) - 1);
            }
            if end - start > room {
                natural
            } else {
                end - start
            }
        }
    };
    let duration = duration.max(MIN_CLIP_DURATION);
    clip.start.checked_add(duration)?;
    (duration <= room).then_some(duration)
}

/// Whether two clips play exactly in sync apart from their sync groups (see
/// [`Timeline::linked_partners`]): explicitly linked clips on one clock, or clips of the
/// same file as long on one clock that belong to no recording and no sync group (a video
/// and its sound placed apart). Parts of a recording (with a [`Clip::link`]) are partners
/// only through their sync group, so a copy stacked on its recording, which plays the
/// same files on the same clock, never takes the recording along.
fn plays_in_sync(a: &Clip, b: &Clip) -> bool {
    if a.edit_link.is_some() || b.edit_link.is_some() {
        return a.edit_link.is_some() && a.edit_link == b.edit_link && same_clock(a, b);
    }
    let media = a.source.media_id();
    !a.auto_sync_disabled
        && !b.auto_sync_disabled
        && a.link.is_none()
        && b.link.is_none()
        && a.sync_group.is_none()
        && b.sync_group.is_none()
        && media.is_some()
        && b.source.media_id() == media
        && a.duration == b.duration
        && same_clock(a, b)
}

/// Whether two clips (explicitly linked, or of one file) play their media on one clock:
/// the same start, `source_in` and speed, and the same length when they play the same
/// file, so the left half of a cut part is no partner of a whole one. Different files
/// may differ in length (a webcam file a frame longer than the screen recording, or one
/// that stopped early; speed changes snap each length to a frame of its own).
fn same_clock(a: &Clip, b: &Clip) -> bool {
    let media = a.source.media_id();
    a.start == b.start
        && a.source_in == b.source_in
        && a.speed == b.speed
        && (media.is_none() || b.source.media_id() != media || a.duration == b.duration)
}

/// [`Timeline::shift_from`] on a track that is not magnetic: clips from `at` on move by
/// `delta`; static clips crossing `at` stretch, or lose their part in the removed time
/// `at + delta..at` (and go when they lie inside it). Overlaps are left to the caller.
fn shift_track(track: &mut Track, at: Time, delta: Time) {
    let gone = at + delta.min(Time::ZERO);
    let mut inside = Vec::new();
    for clip in &mut track.clips {
        if clip.start >= at {
            clip.start += delta;
        } else if clip.is_static() && gone < clip.end() {
            if delta > Time::ZERO || (clip.start < gone && at < clip.end()) {
                // Lengthened or shortened in the middle.
                clip.shift_animations(at - clip.start, delta);
                clip.duration += delta;
            } else if clip.start < gone {
                // Its end lies in the removed time.
                clip.duration = gone - clip.start;
            } else if at < clip.end() {
                // Its start does: the rest follows the time after it.
                clip.source_in = clip.source_time(at);
                clip.rebase_animations(at - clip.start);
                clip.duration = clip.end() - at;
                clip.start = gone;
            } else {
                inside.push(clip.id);
            }
        }
    }
    track.clips.retain(|c| !inside.contains(&c.id));
}

/// [`Timeline::shift_from`] on a magnetic track: static clips change length so that
/// packing moves what follows by `delta` (see there).
fn lengthen_packed(track: &mut Track, from: Time, at: Time, delta: Time) {
    // A still changing its length: its time went into the static clip at its start
    // when it was inserted, and nothing changed where media was.
    if from < at
        && !track
            .clips
            .iter()
            .any(|c| c.contains(from) && c.is_static())
    {
        return;
    }
    // As on other tracks, when that leaves no gap (and nothing in removed time stays).
    let mut shifted = track.clone();
    shift_track(&mut shifted, at, delta);
    if from < at {
        // A static neighbour that absorbed an inserted prefix keeps its packed
        // start. Resizing that prefix also changes its source origin. Move the
        // stored points by the same amount: shift_track already placed them at
        // their final visible moments, so this is only a source-clock rebase.
        for clip in &mut shifted.clips {
            if clip.start == from && clip.is_static() && !clip.is_still() {
                clip.source_in -= delta;
                for marker in &mut clip.markers {
                    marker.source_time -= delta;
                }
            }
        }
    }
    let mut end = Time::ZERO;
    let packed = shifted.clips.iter().all(|c| {
        let next = c.start == end;
        end = c.end();
        next
    });
    if packed {
        *track = shifted;
        return;
    }
    if delta < Time::ZERO {
        return;
    }
    // New time at a cut (packing closes the gap after a media clip across `at`).
    let find =
        |rule: &dyn Fn(&Clip) -> bool| track.clips.iter().position(|c| c.is_static() && rule(c));
    if let Some(i) = find(&|c| c.end() == at) {
        // Before the cut, with a clip after it: it lasts longer.
        track.clips[i].duration += delta;
    } else if let Some(i) = find(&|c| c.start == at) {
        // After the cut: it starts earlier, what it shows moves along.
        let clip = &mut track.clips[i];
        clip.source_in = clip.source_time(clip.start - delta);
        clip.rebase_animations(-delta);
        clip.duration += delta;
    }
}

impl Timeline {
    /// Clips on other unlocked tracks that play exactly in sync with one of `ids`: the
    /// other members of its sync group (the parts of its recording, see
    /// [`Timeline::edit_group_ids`]: a webcam file may be a little longer, a file may
    /// have stopped early; none when the clip is on a locked track), its explicit edit
    /// partners on one clock (also on locked tracks), and clips of the same media and
    /// duration on its clock when neither belongs to a recording (a video and its sound
    /// placed apart, for instance). A copy stacked on a recording never takes the
    /// recording along. The model never adds them to speed operations on its own; the
    /// editor passes `ids` and their partners. (Clip edits take the parts of a recording
    /// along by themselves.) Per id, the partners follow in timeline order.
    pub fn linked_partners(&self, ids: &[ClipId]) -> Vec<ClipId> {
        type Clock = (Time, Time, Speed);
        let mut positions: HashMap<ClipId, (usize, usize)> = HashMap::new();
        // Clips on one clock start together, so a clock holds a clip per track at most.
        let mut by_clock: HashMap<Clock, Vec<(usize, usize)>> = HashMap::new();
        let mut by_group: HashMap<SyncGroupId, Vec<(usize, usize)>> = HashMap::new();
        for (t, track) in self.tracks.iter().enumerate() {
            for (i, clip) in track.clips.iter().enumerate() {
                positions.insert(clip.id, (t, i));
                by_clock
                    .entry((clip.start, clip.source_in, clip.speed))
                    .or_default()
                    .push((t, i));
                if !track.locked
                    && let Some(group) = clip.sync_group
                {
                    by_group.entry(group).or_default().push((t, i));
                }
            }
        }
        let selected: HashSet<ClipId> = ids.iter().copied().collect();
        let mut listed: HashSet<ClipId> = HashSet::new();
        let mut partners = Vec::new();
        for id in ids {
            let Some(&(t, i)) = positions.get(id) else {
                continue;
            };
            let clip = &self.tracks[t].clips[i];
            if clip.source.media_id().is_none()
                && clip.link.is_none()
                && clip.edit_link.is_none()
                && clip.sync_group.is_none()
            {
                continue;
            }
            let mut found: Vec<(usize, usize)> = Vec::new();
            if !self.tracks[t].locked
                && let Some(group) = clip.sync_group
            {
                found.extend(&by_group[&group]);
            }
            let clock = (clip.start, clip.source_in, clip.speed);
            found.extend(by_clock[&clock].iter().filter(|(other_track, other)| {
                *other_track != t
                    && (!self.tracks[*other_track].locked || clip.edit_link.is_some())
                    && plays_in_sync(clip, &self.tracks[*other_track].clips[*other])
            }));
            found.sort_unstable();
            found.dedup();
            for (other_track, other) in found {
                let other = self.tracks[other_track].clips[other].id;
                if other_track != t && !selected.contains(&other) && listed.insert(other) {
                    partners.push(other);
                }
            }
        }
        partners
    }

    /// Plays the clips at `speed` ([`Speed::STILL`]: `SpeedOutOfRange`). Each keeps
    /// its start and the media range it plays, so its length changes to
    /// `timeline_len(span)`; with `grid` its end is snapped to the nearest frame (at
    /// least one frame after the start) and moved back frame by frame while it would
    /// read past the media. Keyframes are rescaled so they stay on their picture and
    /// sound; fades and transitions keep their lengths (refitted like after a trim).
    /// Later clips on each touched track move by the change of length, so gaps and
    /// adjacency stay; clips are handled from the right, so several on one track ripple
    /// correctly. Clips that cannot change speed (or already play at `speed`) are
    /// skipped; `Nothing` when none is left.
    pub(super) fn set_speed_single(
        &mut self,
        ids: &[ClipId],
        speed: Speed,
        grid: Option<FrameRate>,
    ) -> EditResult<()> {
        let caption_tracks = self.caption_tracks();
        if speed.is_still() {
            return Err(EditError::SpeedOutOfRange);
        }
        self.check_unlocked(ids)?;
        let kept =
            self.recordings_without_room(ids, |clip| retimed_duration(clip, speed, grid).is_some());
        let mut updated = Vec::new();
        for (index, track) in self.tracks.iter().enumerate() {
            let targets: Vec<usize> = (0..track.clips.len())
                .rev()
                .filter(|&i| {
                    let c = &track.clips[i];
                    ids.contains(&c.id)
                        && c.can_change_speed()
                        && c.speed != speed
                        && !kept.contains(&c.id)
                })
                .collect();
            if targets.is_empty() {
                continue;
            }
            let mut track = track.clone();
            let mut touched = false;
            for i in targets {
                let clip = &mut track.clips[i];
                let Some(duration) = retimed_duration(clip, speed, grid) else {
                    continue;
                };
                let delta = duration - clip.duration;
                clip.rescale_animations(clip.speed, speed);
                clip.speed = speed;
                clip.duration = duration;
                // Clips are sorted and never overlap: all later ones start after it.
                for later in &mut track.clips[i + 1..] {
                    later.start = later
                        .start
                        .checked_add(delta)
                        .ok_or(EditError::InvalidTime)?;
                    later
                        .start
                        .checked_add(later.duration)
                        .ok_or(EditError::InvalidTime)?;
                }
                touched = true;
            }
            if touched {
                track.normalize();
                updated.push((index, track));
            }
        }
        if !updated.is_empty() {
            for (index, track) in updated {
                self.tracks[index] = track;
            }
            self.sync_caption_tracks(caption_tracks);
            Ok(())
        } else {
            Err(EditError::Nothing)
        }
    }

    /// Changes the speed by dragging an edge of a group of in-sync clips (the dragged
    /// one first, then its [`Timeline::linked_partners`]). Each keeps its `source_in`
    /// and the media range it plays; the speed becomes `Speed::fitting(span, length)` of
    /// the dragged clip for all of them, so a member with a longer or shorter media
    /// range (a linked webcam) gets its own length at that speed and ripples by its
    /// change of end. `End`: the end goes to `t` and later clips on each member's track
    /// move along (ripple). `Start`: the start goes to `t` while the end stays, stopping
    /// at the previous clip. Packing keeps the start of clips on magnetic tracks, so
    /// when a member is on one, the whole group keeps its start, gets `end − t` long and
    /// ripples like at the end (the returned start is then unchanged). Clamped to
    /// 0.1×–10× and to [`MIN_CLIP_DURATION`]; keyframes are rescaled. Returns the
    /// edge's new time. Stills and clips that cannot change speed: `Nothing`.
    pub(super) fn retime_edge_single(
        &mut self,
        ids: &[ClipId],
        edge: Edge,
        t: Time,
    ) -> EditResult<Time> {
        let expanded = self.edit_linked_ids(ids);
        self.check_unlocked(&expanded)?;
        if self.has_edit_links(&expanded)
            && let Some(first) = expanded.first().and_then(|id| self.clip(*id))
        {
            // This gesture derives one common speed from one source span. Different
            // clocks use the numeric speed command, which preserves each start.
            if expanded.iter().any(|id| {
                self.clip(*id).is_some_and(|c| {
                    c.start != first.start
                        || c.source_in != first.source_in
                        || c.speed != first.speed
                })
            }) {
                return Err(EditError::InvalidTime);
            }
        }
        let ids = &expanded;
        let caption_tracks = self.caption_tracks();
        let first = *ids.first().ok_or(EditError::Nothing)?;
        let clip = self.clip(first).ok_or(EditError::NotFound)?.clone();
        if !clip.can_change_speed() {
            return Err(EditError::Nothing);
        }
        self.check_unlocked(ids)?;
        let members: Vec<ClipRef> = ids
            .iter()
            .filter_map(|id| self.find(*id))
            .filter(|r| self.tracks[r.track].clips[r.index].can_change_speed())
            .collect();
        let span = clip.source_span();
        // 10× and 0.1× of the media range, and never shorter than a clip may be.
        let shortest = Speed::MAX
            .timeline_len(span)
            .unwrap_or(MIN_CLIP_DURATION)
            .max(MIN_CLIP_DURATION);
        let longest = Speed::MIN
            .timeline_len_floor(span)
            .unwrap_or(shortest)
            .max(shortest);
        let packed = members.iter().any(|r| self.tracks[r.track].magnetic);
        let ripple = edge == Edge::End || packed;
        let (start, duration) = match edge {
            Edge::End => (clip.start, (t - clip.start).clamp(shortest, longest)),
            Edge::Start if packed => (clip.start, (clip.end() - t).clamp(shortest, longest)),
            Edge::Start => {
                let end = clip.end();
                let mut lower = Time::ZERO;
                for r in &members {
                    if r.index > 0 {
                        lower = lower.max(self.tracks[r.track].clips[r.index - 1].end());
                    }
                }
                let lower = lower.max(end - longest).min(end - shortest);
                let start = t.clamp(lower, end - shortest);
                (start, end - start)
            }
        };
        let speed = Speed::fitting(span, duration);
        // The parts of a recording keep one clock: one that cannot play its media at
        // that speed stops the drag there.
        let fits = |clip: &Clip| {
            clip.source_span() == span || retimed_duration(clip, speed, None).is_some()
        };
        if !self.recordings_without_room(ids, fits).is_empty() {
            return Err(EditError::SourceTooShort);
        }
        for r in members {
            let track = &mut self.tracks[r.track];
            let member = &mut track.clips[r.index];
            let length = if member.source_span() == span {
                duration
            } else {
                let Some(length) = retimed_duration(member, speed, None) else {
                    continue;
                };
                length
            };
            let old_end = member.end();
            member.rescale_animations(member.speed, speed);
            member.speed = speed;
            if !ripple {
                member.start = start;
            }
            member.duration = length;
            // At a start edge the end stays, but for members with another media range.
            let delta = member.end() - old_end;
            for later in &mut track.clips[r.index + 1..] {
                later.start += delta;
            }
            track.normalize();
        }
        self.sync_caption_tracks(caption_tracks);
        Ok(match edge {
            Edge::Start => start,
            Edge::End => start + duration,
        })
    }

    /// Timeline times at which the clip's media begins and ends at its speed (where an
    /// edge drag reaches the media's first and last frame); `None` for stills and
    /// media without a length. A source clock that starts before its media (only a
    /// hand-edited file holds one) has no media before the clip's start, as for
    /// [`Timeline::trim_start`].
    pub fn media_edges(&self, id: ClipId) -> Option<(Time, Time)> {
        let clip = self.clip(id)?;
        let before = clip.media_before()?.max(Time::ZERO);
        let max = clip.max_duration()?;
        Some((clip.start - before, clip.start + max))
    }

    /// Drags an edge of a clip, holding a frame beyond the media (D4). Within the
    /// media this is a plain trim. Beyond it the clip is trimmed to its media edge and a
    /// still of its edge frame ([`Clip::edge_frame`]) fills the rest up to `t`, bounded
    /// by the neighbour on tracks that are not magnetic (magnetic ones pack). The
    /// clip's transition at that edge moves to the still, which belongs to no sync
    /// group. Only clips with a picture hold frames; others are trimmed. The other parts
    /// of the clip's recording are trimmed along: at the end towards `t` as far as each
    /// part's media goes, so none gets shorter (see [`Timeline::trim_linked`]). Clips
    /// edited with an explicit edit link among them are trimmed by one delta instead,
    /// without a still. Returns the dragged edge's new time.
    pub fn extend_edge(
        &mut self,
        id: ClipId,
        edge: Edge,
        t: Time,
        rate: FrameRate,
    ) -> EditResult<Time> {
        let group = self.edit_group_ids(&[id]);
        if group.len() > 1 && self.has_edit_links(&group) {
            return self.trim_linked(id, edge, t);
        }
        // The other parts of a recording are trimmed along; only `id` holds its frame.
        self.guarded(&group, |next| next.extend_edge_single(id, edge, t, rate))
    }

    fn extend_edge_single(
        &mut self,
        id: ClipId,
        edge: Edge,
        t: Time,
        rate: FrameRate,
    ) -> EditResult<Time> {
        let r = self.find(id).ok_or(EditError::NotFound)?;
        if self.tracks[r.track].locked {
            return Err(EditError::Locked);
        }
        let trim = |tl: &mut Timeline, t: Time| match edge {
            Edge::Start => tl.trim_start(id, t),
            Edge::End => tl.trim_end(id, t),
        };
        let has_video = self.tracks[r.track].clips[r.index].source.has_video();
        let Some((media_start, media_end)) = self.media_edges(id).filter(|_| has_video) else {
            return trim(self, t);
        };
        let limit = match edge {
            Edge::Start if t < media_start => media_start,
            Edge::End if t > media_end => media_end,
            _ => return trim(self, t),
        };
        let clip = &self.tracks[r.track].clips[r.index];
        let full = match edge {
            Edge::Start => clip.end() - limit,
            Edge::End => limit - clip.start,
        };
        let mut next = self.clone();
        // The clip stops at its media edge. The other parts of a recording, trimmed
        // along, go on towards `t` as far as their media goes (a webcam file a little
        // longer keeps playing); their media starts with the clip's.
        let reached = trim(&mut next, if edge == Edge::End { t } else { limit })?;
        let r = next.find(id).expect("trimmed above");
        let track = &next.tracks[r.track];
        if track.clips[r.index].duration != full {
            // A neighbour is in the way: no room for a still. (On magnetic tracks the
            // trim always reaches the media edge, though packing keeps the start.)
            *self = next;
            return Ok(reached);
        }
        let (from, to) = match edge {
            Edge::Start => {
                let previous = r.index.checked_sub(1).map(|i| track.clips[i].end());
                let from = match previous {
                    Some(end) if !track.magnetic => t.max(end),
                    _ => t,
                };
                (from.max(Time::ZERO), limit)
            }
            Edge::End => {
                let following = track.clips.get(r.index + 1).map(|c| c.start);
                let to = match following {
                    Some(start) if !track.magnetic => t.min(start),
                    _ => t,
                };
                (limit, to)
            }
        };
        if to - from < MIN_CLIP_DURATION {
            *self = next;
            return Ok(reached);
        }
        let clip = &mut next.tracks[r.track].clips[r.index];
        let at = clip.edge_time(edge, rate);
        let mut still = clip.still(clip.source_time(at), at, from, to - from);
        clip.hand_over_transition(&mut still, edge);
        still.id = next.new_clip_id();
        let still_id = still.id;
        let index = match edge {
            Edge::Start => r.index,
            Edge::End => r.index + 1,
        };
        next.place(r.track, index, still);
        let still = next.clip(still_id).expect("inserted above");
        let edge_time = match edge {
            Edge::Start => still.start,
            Edge::End => still.end(),
        };
        *self = next;
        Ok(edge_time)
    }

    /// Freeze Frame at Playhead (D6): every video clip at `at` on an unlocked track
    /// (hidden ones included; no stills or pictures) gets a still of the frame it shows
    /// there, `length` long, and `length` of time is inserted at `at` on all unlocked
    /// tracks so everything stays in sync:
    ///
    /// - those clips are split at `at`, and so are the sounds of their sync groups (the
    ///   microphone of a recording pauses, also one in a file of its own), the sounds
    ///   explicitly linked (E13) to them that play their file or share their recording
    ///   link on their clock, in no other sync group (a part coupled back to its
    ///   recording with Link; a recording linked to an inset of its file goes on), and
    ///   audio clips of the same media that belong to no recording (a sound detached
    ///   from its video; the sounds of another recording of a file, such as a copy
    ///   playing over it, go on), except on magnetic tracks, which cannot hold a gap:
    ///   their audio keeps playing;
    /// - a video clip frozen less than [`MIN_CLIP_DURATION`] inside one of its edges (a
    ///   playhead between frames) has the time go in at that edge instead, the nearest
    ///   such edge of those clips, unless another clip edge lies between it and `at` or
    ///   at `at`: such a sliver would leave as long a gap at the edge (a frame of what
    ///   lies below at the clip's start; a cross dissolve there falling apart);
    /// - a part shorter than [`MIN_CLIP_DURATION`] that is left is dropped instead of
    ///   split off;
    /// - other media crossing `at` keeps playing (music, separately recorded
    ///   narration); annotations, colors, backgrounds, pictures and stills crossing it
    ///   stretch, their keyframes after `at` moving along; everything after it moves,
    ///   markers too;
    /// - on magnetic tracks, where `at` is a cut, the static clip before it lasts longer
    ///   when something follows it (else the one after it starts earlier), so packing
    ///   moves what follows.
    ///
    /// A clip frozen at its start hands its start transition to the still, as when
    /// holding its first frame, and one frozen at its end (see above) its end
    /// transition, as when holding its last frame. Where another edge kept the time
    /// from going in at the clip's edge, a clip frozen less than [`MIN_CLIP_DURATION`]
    /// inside it hands over its transition there all the same (the audio fade at such
    /// an edge stays with the rest of the clip). The stills of a sync group form one of
    /// their own.
    /// Recordings that the inserted time moves in part (a part on a magnetic track that
    /// takes no time there stays) follow their part on the magnetic track, or the freeze
    /// changes nothing (`Overlap`; see [`Timeline::guarded_in_sync`]). A sound that a
    /// magnetic track keeps playing through the freeze is the exception: it leaves the
    /// halves of its recording. A moving group picture that cannot be frozen (an
    /// unknown-length video) must not keep playing over its paused sound: that freeze
    /// is refused with `Overlap`. Returns the stills' ids; `Nothing` without a video
    /// clip at `at`.
    pub fn freeze_frame(&mut self, at: Time, length: Time) -> EditResult<Vec<ClipId>> {
        self.guarded_in_sync(|next| next.freeze_frame_single(at, length))
    }

    fn freeze_frame_single(&mut self, at: Time, length: Time) -> EditResult<Vec<ClipId>> {
        if length < MIN_CLIP_DURATION || at < Time::ZERO {
            return Err(EditError::InvalidTime);
        }
        let targets: Vec<(usize, Clip)> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| !track.locked)
            .filter_map(|(index, track)| {
                track
                    .clip_at(at)
                    .filter(|c| c.can_hold_frame())
                    .map(|c| (index, c.clone()))
            })
            .collect();
        if targets.is_empty() {
            return Err(EditError::Nothing);
        }
        // The frame each clip shows at the playhead; the time may go in at an edge
        // within a sliver of it.
        let shown = at;
        let at = self.freeze_point(at, &targets);
        let mut cut: Vec<ClipId> = targets.iter().map(|(_, c)| c.id).collect();
        self.check_unlocked(&self.edit_linked_ids(&cut))?;
        let sounds = self.paused_sounds_index();
        self.check_picture_sound_cuts(at, &cut, &sounds)?;
        cut.extend(sounds.of(&cut));
        let paused: Vec<MediaId> = targets
            .iter()
            .filter_map(|(_, c)| c.source.media_id())
            .collect();
        let filled: Vec<usize> = targets.iter().map(|(track, _)| *track).collect();
        let mut next = self.clone();
        let positions = next.insert_time(at, length, &cut, &paused, &filled)?;
        let mut stills = Vec::new();
        let mut edit_links = HashMap::new();
        let mut sync_groups = HashMap::new();
        for (track, target) in &targets {
            let mut still = target.still(target.source_time(shown), shown, at, length);
            if let Some(link) = still.edit_link {
                still.edit_link = Some(
                    *edit_links
                        .entry(link)
                        .or_insert_with(|| EditLinkId(next.next_id())),
                );
            }
            if let Some(group) = target.sync_group {
                still.sync_group = Some(
                    *sync_groups
                        .entry(group)
                        .or_insert_with(|| next.new_sync_group_id()),
                );
            }
            if target.start == at {
                // Not cut: a transition into the clip now leads into the still.
                let r = next.find(target.id).expect("time was only inserted");
                next.tracks[r.track].clips[r.index].hand_over_transition(&mut still, Edge::Start);
            } else if at - target.start < MIN_CLIP_DURATION {
                // Its head, too short to stay, went with the cut that took the
                // transition off the rest: frozen at its start all the same.
                still.transitions.start = target.transitions.start;
            }
            if target.end() == at {
                // Not cut either: the still holds its last frame, and a transition out
                // of the clip now leads out of the still.
                let r = next.find(target.id).expect("time was only inserted");
                next.tracks[r.track].clips[r.index].hand_over_transition(&mut still, Edge::End);
            } else if target.end() - at < MIN_CLIP_DURATION {
                // Its tail went the same way: the still holds its last frame, and a
                // fade-out goes over it as when holding that frame.
                still.transitions.end = target.transitions.end;
            }
            still.id = next.new_clip_id();
            stills.push(still.id);
            next.place(*track, positions[*track], still);
        }
        *self = next;
        Ok(stills)
    }

    /// Where Freeze Frame at `at` inserts its time: at the edge of a frozen clip
    /// (`targets`) that lies less than [`MIN_CLIP_DURATION`] from `at`, the nearest
    /// one, when no other clip edge on any track lies between the two or at `at` (every
    /// clip then meets the time as if frozen at that edge, which the playhead is a
    /// sliver off); else at `at`.
    fn freeze_point(&self, at: Time, targets: &[(usize, Clip)]) -> Time {
        let Some(edge) = targets
            .iter()
            .flat_map(|(_, clip)| [clip.start, clip.end()])
            .filter(|edge| *edge != at && (*edge - at).abs() < MIN_CLIP_DURATION)
            .min_by_key(|edge| (*edge - at).abs())
        else {
            return at;
        };
        let (low, high) = (at.min(edge), at.max(edge));
        let clear = self
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .flat_map(|clip| [clip.start, clip.end()])
            .all(|e| e == edge || e < low || e > high);
        if clear { edge } else { at }
    }

    /// Hold First/Last Frame (D5): inserts `length` of time at the clip's `edge` on
    /// all unlocked tracks (the rules of [`Timeline::freeze_frame`], with this clip's
    /// sounds pausing) and fills it with a still of the clip's edge frame
    /// ([`Clip::edge_frame`]). The clip's transition at that edge moves to the still.
    /// Returns the still's id; `Nothing` for clips without a picture.
    pub fn hold_frame(
        &mut self,
        id: ClipId,
        edge: Edge,
        length: Time,
        rate: FrameRate,
    ) -> EditResult<ClipId> {
        let stills = self.hold_frames(&[id], edge, length, rate)?;
        Ok(*stills
            .first()
            .expect("a clip has room where the time goes in"))
    }

    /// Hold First/Last Frame of several clips (see [`Timeline::hold_frame`]). Clips
    /// that hold together get the time inserted once, not once each, so they stay in
    /// sync with each other and with everything else: those whose `edge` lies at the
    /// same time, and clips that play in sync (see [`Timeline::linked_partners`]),
    /// like the screen and the webcam of a recording, whose ends may lie apart (a
    /// webcam file a frame longer, or one that stopped early). The time then goes in
    /// at the last of their ends with all their media pausing, and a clip ending
    /// before it holds its frame from its end on until the inserted time is over, as
    /// far as its track is free (on magnetic tracks what follows it moves along). The
    /// stills of a sync group that start together form one of their own.
    /// Holds at different times insert their own time each, from the right, so each
    /// goes in where its clips' edge was. Clips without a picture are skipped
    /// (`Nothing` when none is left), and so is a still without room. Recordings that
    /// the inserted time moves in part follow, or nothing changes (`Overlap`), as for
    /// [`Timeline::freeze_frame`]. A partial hold that would pause a group's sound
    /// while an unheld picture keeps playing is also refused with `Overlap`.
    /// Returns the stills' ids in the order of `ids`.
    pub fn hold_frames(
        &mut self,
        ids: &[ClipId],
        edge: Edge,
        length: Time,
        rate: FrameRate,
    ) -> EditResult<Vec<ClipId>> {
        self.guarded_in_sync(|next| next.hold_frames_single(ids, edge, length, rate))
    }

    fn hold_frames_single(
        &mut self,
        ids: &[ClipId],
        edge: Edge,
        length: Time,
        rate: FrameRate,
    ) -> EditResult<Vec<ClipId>> {
        let expanded = self.edit_linked_ids(ids);
        let ids = &expanded;
        self.check_unlocked(ids)?;
        let mut targets: Vec<(usize, Clip)> = Vec::new();
        let mut taken = HashSet::new();
        for id in ids {
            let r = self.find(*id).expect("checked above");
            let clip = &self.tracks[r.track].clips[r.index];
            if clip.can_hold_frame() && taken.insert(*id) {
                targets.push((r.track, clip.clone()));
            }
        }
        if targets.is_empty() {
            return Err(EditError::Nothing);
        }
        if length < MIN_CLIP_DURATION {
            return Err(EditError::InvalidTime);
        }
        let edge_of = |c: &Clip| match edge {
            Edge::Start => c.start,
            Edge::End => c.end(),
        };
        // Targets hold together when their edges lie at one time, when they belong to
        // one sync group, or when they play in sync: united by index.
        let mut parent: Vec<usize> = (0..targets.len()).collect();
        fn root(parent: &mut [usize], i: usize) -> usize {
            let mut r = i;
            while parent[r] != r {
                r = parent[r];
            }
            let mut j = i;
            while parent[j] != r {
                let next = parent[j];
                parent[j] = r;
                j = next;
            }
            r
        }
        fn unite(parent: &mut [usize], a: usize, b: usize) {
            let (a, b) = (root(parent, a), root(parent, b));
            parent[a.max(b)] = a.min(b);
        }
        let mut by_edge: HashMap<Time, usize> = HashMap::new();
        let mut by_group: HashMap<SyncGroupId, usize> = HashMap::new();
        // Clips on one clock start together: a clock holds a target per track at most.
        let mut by_clock: HashMap<(Time, Time, Speed), Vec<usize>> = HashMap::new();
        for (i, (_, clip)) in targets.iter().enumerate() {
            let first = *by_edge.entry(edge_of(clip)).or_insert(i);
            unite(&mut parent, first, i);
            if let Some(group) = clip.sync_group {
                let first = *by_group.entry(group).or_insert(i);
                unite(&mut parent, first, i);
            }
            let same = by_clock
                .entry((clip.start, clip.source_in, clip.speed))
                .or_default();
            for &j in same.iter() {
                if plays_in_sync(&targets[j].1, clip) {
                    unite(&mut parent, j, i);
                }
            }
            same.push(i);
        }
        // (where the time goes in, members) per group, in the order of the targets.
        // Clips holding their first frame together start at the same time.
        let mut groups: Vec<(Time, Vec<usize>)> = Vec::new();
        let mut group_at: HashMap<usize, usize> = HashMap::new();
        for (i, (_, clip)) in targets.iter().enumerate() {
            let r = root(&mut parent, i);
            match group_at.get(&r) {
                Some(&g) => {
                    let (at, members) = &mut groups[g];
                    *at = (*at).max(edge_of(clip));
                    members.push(i);
                }
                None => {
                    group_at.insert(r, groups.len());
                    groups.push((edge_of(clip), vec![i]));
                }
            }
        }
        // Time inserted further right leaves the edges before it where they are.
        groups.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let mut next = self.clone();
        let mut stills = vec![None; targets.len()];
        let mut edit_links = HashMap::new();
        let mut sync_groups = HashMap::new();
        let sounds = self.paused_sounds_index();
        for (at, members) in groups {
            let paused: Vec<MediaId> = members
                .iter()
                .filter_map(|i| targets[*i].1.source.media_id())
                .collect();
            let filled: Vec<usize> = members.iter().map(|i| targets[*i].0).collect();
            let held: Vec<ClipId> = members.iter().map(|i| targets[*i].1.id).collect();
            let cut = sounds.of(&held);
            next.check_picture_sound_cuts(at, &held, &sounds)?;
            next.insert_time(at, length, &cut, &paused, &filled)?;
            for i in members {
                let (track, clip) = &targets[i];
                let r = next.find(clip.id).expect("time was only inserted");
                let (position, from) = match edge {
                    Edge::Start => (r.index, at),
                    Edge::End => (r.index + 1, clip.end()),
                };
                // A clip ending before `at` holds until the time inserted there is over,
                // up to what stayed after it.
                let mut to = at + length;
                let on_track = &next.tracks[*track];
                if !on_track.magnetic
                    && let Some(following) = on_track.clips.get(position)
                {
                    to = to.min(following.start);
                }
                if to - from < MIN_CLIP_DURATION {
                    continue;
                }
                let frame_at = clip.edge_time(edge, rate);
                let mut still = clip.still(clip.source_time(frame_at), frame_at, from, to - from);
                if let Some(link) = still.edit_link {
                    still.edit_link = Some(
                        *edit_links
                            .entry((link, from))
                            .or_insert_with(|| EditLinkId(next.next_id())),
                    );
                }
                if let Some(group) = clip.sync_group {
                    still.sync_group = Some(
                        *sync_groups
                            .entry((group, from))
                            .or_insert_with(|| next.new_sync_group_id()),
                    );
                }
                next.tracks[r.track].clips[r.index].hand_over_transition(&mut still, edge);
                still.id = next.new_clip_id();
                stills[i] = Some(still.id);
                next.place(*track, position, still);
            }
        }
        *self = next;
        Ok(stills.into_iter().flatten().collect())
    }

    /// Sets the length of a still and of the stills linked to it (the same length on
    /// unlocked tracks and the same start, give or take a dropped sub-millisecond head
    /// on magnetic tracks, as one Freeze Frame creates them). The difference is inserted
    /// or removed at their end on all unlocked tracks (see [`Timeline::shift_from`];
    /// magnetic tracks follow like the others where a static clip lies at the still's
    /// start, and stay as they are where media does), so what follows keeps in sync and
    /// the result is what inserting that length in the first place gives. (Keyframes
    /// that a trim left before the start of a clip whose start then grew over the still
    /// on a magnetic track are the exception: they stay over the still.) Static clips
    /// lose what lies in removed time. Shrinking fails with `Overlap` when something
    /// that stays (media in the removed time or crossing the end) is in the way on a
    /// track that is not magnetic. Recordings that the change moves in part follow, or
    /// nothing changes (`Overlap`), as for [`Timeline::freeze_frame`].
    pub fn set_still_length(&mut self, id: ClipId, length: Time) -> EditResult<()> {
        self.guarded_in_sync(|next| next.set_still_length_single(id, length))
    }

    fn set_still_length_single(&mut self, id: ClipId, length: Time) -> EditResult<()> {
        self.check_unlocked(&self.edit_linked_ids(&[id]))?;
        let r = self.find(id).ok_or(EditError::NotFound)?;
        if self.tracks[r.track].locked {
            return Err(EditError::Locked);
        }
        let still = self.tracks[r.track].clips[r.index].clone();
        if !still.is_still() {
            return Err(EditError::Nothing);
        }
        if length < MIN_CLIP_DURATION {
            return Err(EditError::InvalidTime);
        }
        let delta = length - still.duration;
        if delta == Time::ZERO {
            return Err(EditError::Nothing);
        }
        let linked: Vec<(usize, ClipId)> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.locked)
            .flat_map(|(index, t)| t.clips.iter().map(move |c| (index, c)))
            .filter(|(_, c)| {
                c.is_still()
                    && (c.start - still.start).abs() < MIN_CLIP_DURATION
                    && c.duration == still.duration
            })
            .map(|(index, c)| (index, c.id))
            .collect();
        let filled: Vec<usize> = linked.iter().map(|(track, _)| *track).collect();
        let resize = |tl: &mut Timeline| {
            for (_, id) in &linked {
                let r = tl.find(*id).expect("linked stills stay");
                tl.tracks[r.track].clips[r.index].duration = length;
                tl.tracks[r.track].normalize();
            }
        };
        let mut next = self.clone();
        // Removed time also takes the end off the stills on tracks that are not
        // magnetic, so what follows them can move back.
        next.shift_from(still.start, still.end(), delta, &filled)?;
        resize(&mut next);
        *self = next;
        Ok(())
    }

    /// Makes room for `length` at `at` on all unlocked tracks: the clips `cut` and the
    /// audio-only clips of the `paused` media that belong to no recording (no link and
    /// no sync group: a recording's sounds pause with their group or their explicit
    /// partner, which the caller puts into `cut`, see [`Timeline::paused_sounds_index`]) that
    /// cross `at` are cut there (not the audio on magnetic tracks,
    /// which cannot hold a gap; the right-hand parts form sync groups of their own, see
    /// [`Timeline::separate_sync_groups_at`]; a part too short to stay goes, and the
    /// rest keeps its audio fade at that edge), then everything from `at` on moves (see
    /// [`Timeline::shift_from`]; the caller puts stills onto the `filled` tracks).
    /// Returns, per track, the index of the first clip after the cut: where a still goes
    /// (packing moves the clips of magnetic tracks, so their times no longer tell).
    fn insert_time(
        &mut self,
        at: Time,
        length: Time,
        cut: &[ClipId],
        paused: &[MediaId],
        filled: &[usize],
    ) -> EditResult<Vec<usize>> {
        let mut crossing = Vec::new();
        for track in self.tracks.iter().filter(|t| !t.locked) {
            for clip in track.clips.iter().filter(|c| c.start < at && at < c.end()) {
                let paused_audio = !track.magnetic
                    && !clip.source.has_video()
                    && clip.link.is_none()
                    && clip.sync_group.is_none()
                    && clip.source.media_id().is_some_and(|m| paused.contains(&m));
                if cut.contains(&clip.id) || paused_audio {
                    crossing.push(clip.id);
                }
            }
        }
        let mut cut_links = Vec::new();
        let mut rights = Vec::new();
        for id in crossing {
            let edges = self
                .clip(id)
                .map(|c| (c.start, c.end(), c.audio.fade_in, c.audio.fade_out));
            let Some(right) = self.cut_at(id, at) else {
                // A part shorter than a clip went instead of being split off: the rest
                // starts or ends within that much of its old edge, which keeps its
                // audio fade as when the time goes in right at the edge.
                if let (Some((start, end, fade_in, fade_out)), Some(rest)) =
                    (edges, self.clip_mut(id))
                {
                    if rest.start != start {
                        rest.audio.fade_in = fade_in;
                    }
                    if rest.end() != end {
                        rest.audio.fade_out = fade_out;
                    }
                }
                continue;
            };
            rights.push(right);
            if let Some(link) = self.clip(right).and_then(|clip| clip.edit_link) {
                cut_links.push(link);
            }
        }
        let _ = self.separate_edit_links_at(at, &cut_links);
        self.separate_sync_groups_at(at, &rights);
        // Shifting keeps the order of every track.
        let positions = self
            .tracks
            .iter()
            .map(|track| {
                track
                    .clips
                    .iter()
                    .position(|c| c.start >= at)
                    .unwrap_or(track.clips.len())
            })
            .collect();
        self.shift_from(at, at, length, filled)?;
        Ok(positions)
    }

    /// Puts `clip` (its id already set) onto track `index` at `position`; magnetic
    /// tracks then pack around it.
    fn place(&mut self, index: usize, position: usize, mut clip: Clip) {
        let track = &mut self.tracks[index];
        if track.magnetic {
            // Where packing puts it, so that sorting keeps it at `position`.
            clip.start = position
                .checked_sub(1)
                .map_or(Time::ZERO, |i| track.clips[i].end());
        }
        track.clips.insert(position, clip);
        track.normalize();
    }

    /// Inserts `delta` of time at `at` on unlocked tracks, or removes `−delta` of time
    /// before it (as a ripple delete of `at + delta..at` would): everything that starts
    /// at or after `at` moves by `delta`; static clips (annotations, colors,
    /// backgrounds, pictures, stills) crossing `at` stretch, and those in the removed
    /// time lose their part in it (or go, when they lie inside it); media clips crossing
    /// it stay. Keyframes stay with what they were set on (see
    /// [`Clip::shift_animations`]). Markers at or after `at` move.
    ///
    /// Magnetic tracks hold no time that nothing fills (packing closes it), so there no
    /// clip moves (keeping their order); static clips change length instead. The time
    /// goes in or out at `at` as on other tracks when that leaves no gap: a static clip
    /// across `at` stretches, and static clips lose what lies in removed time (media in
    /// it or across its edges keeps the track as it is). New time
    /// at a cut goes into the static clip before the cut (its end changes), which has a
    /// clip after it there, else into the one after it (its start changes). Without
    /// one, media keeps playing there, and a track that ends at the cut stays as it is
    /// (nothing after it has to keep in sync). Time that began at `from` (a still
    /// changing its length) went into the static clip at `from` when it was inserted:
    /// with media there (or nothing) the track stays as it is, as it did then. The
    /// `filled` tracks are left alone, as the caller fills the time there with a still.
    ///
    /// Fails without changes when clips would overlap or pass each other (`Overlap`), or
    /// when a clip would start before zero or get shorter than [`MIN_CLIP_DURATION`].
    pub(super) fn shift_from(
        &mut self,
        from: Time,
        at: Time,
        delta: Time,
        filled: &[usize],
    ) -> EditResult<()> {
        let tracks: Vec<_> = (0..self.tracks.len())
            .filter(|index| !self.tracks[*index].locked)
            .collect();
        self.check_linked_tracks(&tracks, from.min(at + delta.min(Time::ZERO)), None)?;
        let mut next = self.clone();
        for (index, track) in next.tracks.iter_mut().enumerate() {
            if track.locked || (track.magnetic && filled.contains(&index)) {
                continue;
            }
            if track.magnetic {
                lengthen_packed(track, from, at, delta);
            } else {
                shift_track(track, at, delta);
            }
            if track
                .clips
                .iter()
                .any(|c| c.start < Time::ZERO || c.duration < MIN_CLIP_DURATION)
            {
                return Err(EditError::InvalidTime);
            }
            // Checked in the old order: a clip moving back past one that stays (in the
            // removed time) is in its way, too.
            if !track.magnetic && track.clips.windows(2).any(|p| p[1].start < p[0].end()) {
                return Err(EditError::Overlap);
            }
            track.normalize();
        }
        for marker in &mut next.markers {
            if marker.time >= at {
                marker.time = (marker.time + delta).clamp_min(Time::ZERO);
            }
        }
        next.markers.sort_by_key(|m| m.time);
        next.captions.shift_from(at, delta);
        next.camera = self
            .camera
            .as_ref()
            .map(|camera| {
                if delta > Time::ZERO {
                    camera.insert_time(at, delta)
                } else if delta < Time::ZERO {
                    camera.delete_range(at + delta, at)
                } else {
                    Ok(camera.clone())
                }
            })
            .transpose()?;
        *self = next;
        Ok(())
    }
}

// This opt-in checker qualifies only the ordinary-Media automation path. It does
// not change the old UI speed operation, Time/FrameRate or retiming semantics.
#[derive(Clone, Copy)]
struct MediaSpeedClock {
    start: Time,
    duration: Time,
    speed: Speed,
}
fn media_speed_time(value: i128) -> EditResult<Time> {
    i64::try_from(value)
        .map(Time)
        .map_err(|_| EditError::InvalidTime)
}
pub(super) fn check_frame_grid(rate: FrameRate, at: Time) -> EditResult<()> {
    if rate.num == 0 || rate.den == 0 || at < Time::ZERO {
        return Err(EditError::InvalidTime);
    }
    if i128::from(rate.num) > i128::from(rate.den) * i128::from(crate::time::TICKS_PER_SECOND) {
        return Err(EditError::InvalidTime);
    }
    let index = rate.frame_index(at);
    i64::try_from(index).map_err(|_| EditError::InvalidTime)?;
    i64::try_from(index + 1).map_err(|_| EditError::InvalidTime)?;
    let floor = media_speed_time(rate.frame_ticks(index))?;
    let next = media_speed_time(rate.frame_ticks(index + 1))?;
    // Sub-tick/exotic grids whose adjacent rounded frames cannot bracket this
    // integer tick are conservatively refused, never used in the old while loop.
    if floor > at || next <= at {
        return Err(EditError::InvalidTime);
    }
    Ok(())
}
fn media_speed_duration(clip: &Clip, speed: Speed, grid: Option<FrameRate>) -> EditResult<Time> {
    let source_len = clip.source_len.ok_or(EditError::InvalidTime)?;
    if !matches!(clip.source, ClipSource::Media { .. })
        || !clip.can_change_speed()
        || clip.source_in < Time::ZERO
        || source_len < clip.source_in
        || speed.is_still()
    {
        return Err(EditError::InvalidTime);
    }
    let span = clip.speed.source_len_wide(clip.duration);
    media_speed_time(span)?;
    let room = i128::from(source_len.ticks()) - i128::from(clip.source_in.ticks());
    media_speed_time(room)?;
    let denominator = i128::from(speed.ppm());
    // Qualify every narrowing performed by the existing private duration helper,
    // even if its eventual min would hide an oversized natural span/capacity.
    let capacity = ((room + 1) * 1_000_000 - 1).div_euclid(denominator);
    media_speed_time(capacity)?;
    let numerator = span * 1_000_000;
    let natural =
        numerator.div_euclid(denominator) + i128::from(numerator.rem_euclid(denominator) != 0);
    media_speed_time(natural)?;
    let probe = media_speed_time(i128::from(clip.start.ticks()) + natural.min(capacity))?;
    if let Some(rate) = grid {
        check_frame_grid(rate, clip.start)?;
        check_frame_grid(rate, probe)?;
        let first = rate.time_of_frame(rate.frame_at(clip.start) + 1);
        let end = rate.snap_nearest(probe).max(first);
        check_frame_grid(rate, end)?;
    }
    // All old source/grid intermediates are now representable. Reuse exactly
    // the model's quantization/source-fitting choice, rather than reproducing it.
    let duration = retimed_duration(clip, speed, grid).ok_or(EditError::SourceTooShort)?;
    media_speed_time(i128::from(clip.start.ticks()) + i128::from(duration.ticks()))?;
    let source_end = i128::from(clip.source_in.ticks()) + speed.source_len_wide(duration);
    media_speed_time(speed.source_len_wide(duration))?;
    media_speed_time(source_end)?;
    if source_end > i128::from(source_len.ticks()) {
        return Err(EditError::SourceTooShort);
    }
    Ok(duration)
}
fn media_speed_keys(clip: &Clip, after: MediaSpeedClock) -> EditResult<()> {
    let valid = std::cell::Cell::new(true);
    let map = |time: Time| {
        let n = i128::from(time.ticks()) * i128::from(clip.speed.ppm());
        let divisor = i128::from(after.speed.ppm());
        let scaled = if clip.speed == after.speed || clip.is_still() || after.speed.is_still() {
            i128::from(time.ticks())
        } else {
            let magnitude = (n.abs() + divisor / 2) / divisor;
            if n < 0 { -magnitude } else { magnitude }
        };
        if media_speed_time(scaled).is_err()
            || media_speed_time(i128::from(after.start.ticks()) + scaled).is_err()
        {
            valid.set(false);
        }
        time // Read-only identity traversal, not another retiming implementation.
    };
    let mut transform = clip.transform.clone();
    transform.map_times(map);
    let mut volume = clip.audio.volume.clone();
    volume.map_times(map);
    if let ClipSource::Annotation(annotation) = &clip.source {
        let mut annotation = annotation.clone();
        annotation.map_times(map);
    }
    if valid.get() {
        Ok(())
    } else {
        Err(EditError::InvalidTime)
    }
}
fn media_speed_caption_support(
    timeline: &Timeline,
    after: &HashMap<ClipId, MediaSpeedClock>,
) -> EditResult<()> {
    if timeline.captions.cues.is_empty() {
        return Ok(());
    }
    let mut low = i128::MAX;
    let mut high = i128::MIN;
    let mut add = |time: i128| -> EditResult<()> {
        media_speed_time(time)?;
        low = low.min(time);
        high = high.max(time);
        Ok(())
    };
    for cue in &timeline.captions.cues {
        add(i128::from(cue.start.ticks()))?;
        add(i128::from(cue.end.ticks()))?;
        for curve in cue.visual_curves() {
            for key in &curve.opacity.keyframes {
                add(i128::from(cue.start.ticks()) + i128::from(key.time.ticks()))?;
            }
        }
    }
    let mut mapped_low = low;
    let mut mapped_high = high;
    for old in timeline.tracks.iter().flat_map(|track| &track.clips) {
        let new = after[&old.id];
        // Direct speed ripple preserves gaps; magnetic tracks are admitted
        // gapless. With group re-placement excluded below, gap maps are only
        // unchanged gaps or translations by a neighboring start/end delta.
        for delta in [
            i128::from(new.start.ticks()) - i128::from(old.start.ticks()),
            i128::from(new.start.ticks()) + i128::from(new.duration.ticks())
                - i128::from(old.start.ticks())
                - i128::from(old.duration.ticks()),
        ] {
            mapped_low = mapped_low.min(low + delta);
            mapped_high = mapped_high.max(high + delta);
        }
        for time in [low, high] {
            let offset = time - i128::from(old.start.ticks());
            let mapped = if old.is_still() || new.speed.is_still() {
                i128::from(new.start.ticks()) + offset
            } else {
                let source = i128::from(old.source_in.ticks())
                    + (offset * i128::from(old.speed.ppm())).div_euclid(1_000_000);
                let n = (source - i128::from(old.source_in.ticks())) * 1_000_000;
                let d = i128::from(new.speed.ppm());
                i128::from(new.start.ticks()) + n.div_euclid(d) + i128::from(n.rem_euclid(d) != 0)
            };
            mapped_low = mapped_low.min(mapped);
            mapped_high = mapped_high.max(mapped);
        }
    }
    media_speed_time(mapped_low)?;
    media_speed_time(mapped_high)?;
    // Conservative support bound for the local phases of every possible
    // retained/joined portion. Refuse uncertain saturation, never clamp keys.
    media_speed_time(mapped_low - mapped_high.max(0))?;
    Ok(())
}

impl Timeline {
    /// Read-only representability proof for complete, ordinary-Media speed
    /// targets. This is opt-in automation admission, not a general UI repair.
    /// Source/grid/key/ripple narrowing must be safe before calling set_speed.
    /// Uncertain extreme fields or groups needing additional re-placement refuse.
    pub fn check_media_speed_representable(
        &self,
        ids: &[ClipId],
        speed: Speed,
        grid: Option<FrameRate>,
    ) -> EditResult<()> {
        self.validate().map_err(|_| EditError::InvalidTime)?;
        if speed.is_still() || ids.is_empty() {
            return Err(EditError::InvalidTime);
        }
        let wanted: HashSet<_> = ids.iter().copied().collect();
        if wanted.len() != ids.len()
            || self
                .edit_linked_ids(ids)
                .iter()
                .any(|id| !wanted.contains(id))
        {
            return Err(EditError::InvalidTime);
        }
        self.check_unlocked(ids)?;
        let mut durations = HashMap::new();
        for id in ids {
            let clip = self.clip(*id).ok_or(EditError::NotFound)?;
            durations.insert(*id, media_speed_duration(clip, speed, grid)?);
        }
        let mut clocks = HashMap::new();
        for track in &self.tracks {
            let mut starts: Vec<_> = track
                .clips
                .iter()
                .map(|clip| i128::from(clip.start.ticks()))
                .collect();
            let mut lengths: Vec<_> = track.clips.iter().map(|clip| clip.duration).collect();
            let mut touched = false;
            // Match only the operation's ordering to prove every intermediate +=
            // is safe. Durations themselves come from the existing helper above.
            for index in (0..track.clips.len()).rev() {
                let clip = &track.clips[index];
                if !wanted.contains(&clip.id) || clip.speed == speed {
                    continue;
                }
                let duration = durations[&clip.id];
                let delta = i128::from(duration.ticks()) - i128::from(clip.duration.ticks());
                media_speed_time(delta)?;
                lengths[index] = duration;
                media_speed_time(starts[index] + i128::from(duration.ticks()))?;
                for later in index + 1..track.clips.len() {
                    starts[later] += delta;
                    media_speed_time(starts[later])?;
                    media_speed_time(starts[later] + i128::from(lengths[later].ticks()))?;
                }
                touched = true;
            }
            if touched && track.magnetic {
                let mut start = 0i128;
                for index in 0..track.clips.len() {
                    starts[index] = start;
                    start += i128::from(lengths[index].ticks());
                    media_speed_time(start)?;
                }
            }
            for (index, clip) in track.clips.iter().enumerate() {
                let start = media_speed_time(starts[index])?;
                let after = MediaSpeedClock {
                    start,
                    duration: lengths[index],
                    speed: if wanted.contains(&clip.id) {
                        speed
                    } else {
                        clip.speed
                    },
                };
                media_speed_time(i128::from(start.ticks()) + i128::from(after.duration.ticks()))?;
                media_speed_keys(clip, after)?;
                clocks.insert(clip.id, after);
            }
        }
        for group in self.sync_groups() {
            let first = self.clip(group[0]).ok_or(EditError::NotFound)?;
            let first_after = clocks[&first.id];
            let same_source_clock = group.iter().all(|id| {
                self.clip(*id).is_some_and(|clip| {
                    clip.source_in == first.source_in && clocks[id].speed == first_after.speed
                })
            });
            if same_source_clock && group.iter().any(|id| clocks[id].start != first_after.start) {
                return Err(EditError::UnsupportedGroup(
                    "checked speed cannot prove sync-group re-placement".into(),
                ));
            }
        }
        media_speed_caption_support(self, &clocks)
    }
}

#[cfg(test)]
#[path = "speed/media_speed_checked_tests.rs"]
mod media_speed_checked_tests;
