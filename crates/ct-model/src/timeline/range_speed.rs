//! Speed of Range: plays a stretch of the timeline faster or slower on all tracks at
//! once (a screen recording with its microphone and webcam, say), so everything in it
//! keeps in sync.

use std::collections::{HashMap, HashSet};

use super::*;

impl Timeline {
    /// Plays `[start, end)` of the given tracks (all unlocked ones when `None`) `factor`
    /// times as fast. The range gets `timeline_len(end − start)` long at `factor`, with
    /// `grid` its end snapped to the nearest frame (at least one frame after `start`),
    /// or to the frame on the other side when only that keeps every clip within
    /// 0.1×–10×. Every time `t` moves to `start + round((t − start) · new / old)` inside
    /// the range and by the change of length after it, so clips that touched still
    /// touch. Media clips crossing `start` or `end` are cut there first and keep the
    /// media range they play at a new speed (`SpeedOutOfRange` when that leaves
    /// 0.1×–10×); a cut-off piece inside the range that would last less than
    /// [`MIN_CLIP_DURATION`] at its new length (however short it was before) goes to the
    /// part inside the range that plays on its media (its clip was split right next to
    /// it; the parts of a sync group take such pieces all or none), else stays with the
    /// rest of its clip (or goes when it was that short before the change, too); a piece
    /// outside the range that short goes, as a cut drops it, and a whole clip that would
    /// is dropped. Stills,
    /// pictures, colors, annotations and backgrounds are not cut: their edges and
    /// keyframes move like the times they are at, so they change length and a
    /// background's animation runs on without a jump. Keyframes of media clips scale
    /// with their clip; fades and transitions keep their lengths (refitted like after a
    /// trim). Markers are mapped. Locked tracks are left alone. The parts of a
    /// recording in the range keep one clock: they all get the slowest of the speeds
    /// that fit their lengths (they differ by rounding when the parts differ in length,
    /// like a webcam a frame longer), and recordings that the change moves in part (on
    /// magnetic tracks, the pieces after the range too) follow, or nothing changes
    /// (`Overlap`; see [`Timeline::follow_recordings`]), as when the members of a sync
    /// group on the tracks it changes would not keep one clock. The pieces of a sync
    /// group inside the range form one of their own, and so do those after it; its parts
    /// on tracks left alone that cross an edge of the range leave it (see
    /// [`Timeline::separate_sync_groups_at`]). Returns the new range.
    pub fn speed_range(
        &mut self,
        start: Time,
        end: Time,
        factor: Speed,
        grid: Option<FrameRate>,
        tracks: Option<&[usize]>,
    ) -> EditResult<(Time, Time)> {
        self.guarded(&[], |next| {
            next.speed_range_single(start, end, factor, grid, tracks)
        })
    }

    fn speed_range_single(
        &mut self,
        start: Time,
        end: Time,
        factor: Speed,
        grid: Option<FrameRate>,
        tracks: Option<&[usize]>,
    ) -> EditResult<(Time, Time)> {
        if end <= start || start < Time::ZERO {
            return Err(EditError::InvalidTime);
        }
        let old = end - start;
        let natural = factor
            .checked_timeline_len(old)
            .ok_or(EditError::SpeedOutOfRange)?;
        let target = start.checked_add(natural).ok_or(EditError::InvalidTime)?;
        let lengths = match grid {
            None => vec![natural],
            Some(rate) => {
                super::speed::check_frame_grid(rate, start)?;
                super::speed::check_frame_grid(rate, target)?;
                // At least one frame: up to the first frame boundary after the start.
                let first = rate.time_of_frame(rate.frame_at(start) + 1);
                let nearest = rate.snap_nearest(target);
                let other = if nearest <= target {
                    rate.snap_ceil(target)
                } else {
                    rate.snap_floor(target)
                };
                let mut lengths = vec![nearest.max(first) - start];
                let other = other.max(first) - start;
                if other != lengths[0] && other != old {
                    lengths.push(other);
                }
                lengths
            }
        };
        let mut result = Err(EditError::Nothing);
        for new in lengths {
            let new = new.max(MIN_CLIP_DURATION);
            let new_end = start.checked_add(new).ok_or(EditError::InvalidTime)?;
            if new == old {
                return Err(EditError::Nothing);
            }
            match self.with_range_length(start, end, new, tracks) {
                Ok(next) if next == *self => return Err(EditError::Nothing),
                Ok(next) => {
                    *self = next;
                    return Ok((start, new_end));
                }
                // The other frame may keep the speeds within the limits.
                Err(EditError::SpeedOutOfRange) => result = Err(EditError::SpeedOutOfRange),
                Err(err) => return Err(err),
            }
        }
        result
    }

    /// The timeline with `[start, end)` of the given tracks played in `new` (see
    /// [`Timeline::speed_range`]).
    fn with_range_length(
        &self,
        start: Time,
        end: Time,
        new: Time,
        tracks: Option<&[usize]>,
    ) -> EditResult<Timeline> {
        let old = end - start;
        let delta = new - old;
        // Retained keys can lie beyond the visible edit. Keep intermediate
        // clocks wide and reject the candidate if a stored result cannot fit.
        let overflow = std::cell::Cell::new(false);
        let narrow = |ticks: i128| {
            Time(i64::try_from(ticks).unwrap_or_else(|_| {
                overflow.set(true);
                0
            }))
        };
        let scaled = |ticks: i128| {
            let n = ticks * i128::from(new.ticks());
            let o = i128::from(old.ticks());
            let magnitude = (n.abs() + o / 2) / o;
            if n < 0 { -magnitude } else { magnitude }
        };
        let mapped = |ticks: i128| {
            let first = i128::from(start.ticks());
            if ticks <= first {
                ticks
            } else if ticks >= i128::from(end.ticks()) {
                ticks + i128::from(delta.ticks())
            } else {
                first + scaled(ticks - first)
            }
        };
        let scale = |d: Time| narrow(scaled(i128::from(d.ticks())));
        let map = |t: Time| narrow(mapped(i128::from(t.ticks())));
        let indices = self.range_tracks(tracks);
        for &index in &indices {
            map(self.tracks[index].end());
        }
        if tracks.is_none() {
            for cue in &self.captions.cues {
                let new_start = map(cue.start);
                if new_start.checked_add(MIN_CLIP_DURATION).is_none() {
                    return Err(EditError::InvalidTime);
                }
                map(cue.end);
            }
        }
        if overflow.get() {
            return Err(EditError::InvalidTime);
        }
        self.check_linked_tracks(&indices, start, None)?;
        let mut next = self.clone();
        let mut cut_links = Vec::new();
        // Only whole media clips lie inside the range afterwards (see `delete_range`).
        // Per track, the (left, right) parts of each split, by edge; and the right-hand
        // parts made at the start and at the end of the range.
        let mut cuts: Vec<Vec<(Time, ClipId, ClipId)>> = vec![Vec::new(); indices.len()];
        let mut rights: [Vec<ClipId>; 2] = Default::default();
        for (track_cuts, &index) in cuts.iter_mut().zip(&indices) {
            for (boundary, at) in [start, end].into_iter().enumerate() {
                let crossing: Vec<ClipId> = next.tracks[index]
                    .clips
                    .iter()
                    .filter(|c| !c.is_static() && c.start < at && at < c.end())
                    .map(|c| c.id)
                    .collect();
                for id in crossing {
                    if let Some(right) = next.cut_at_range_edge(id, at, boundary == 0) {
                        track_cuts.push((at, id, right));
                        rights[boundary].push(right);
                        if let Some(link) = next.clip(right).and_then(|clip| clip.edit_link) {
                            cut_links.push(link);
                        }
                    }
                }
            }
        }
        next.separate_sync_groups_at(start, &rights[0]);
        next.separate_sync_groups_at(end, &rights[1]);
        // The pieces as cut: recordings that packing moves in part follow from here.
        let cut = next.clone();
        // The members of sync groups inside the range, by the clock they played on.
        type Clock = (SyncGroupId, Time, Time, Speed);
        let mut clocks: HashMap<Clock, Vec<ClipId>> = HashMap::new();
        // Per track, the clips that would get shorter than a clip may be, with their new
        // length; and the media clips that stay inside the range, with the media span
        // they play.
        let mut shorts: Vec<Vec<(ClipId, Time)>> = Vec::with_capacity(indices.len());
        let mut spans: HashMap<ClipId, Time> = HashMap::new();
        for &index in &indices {
            let mut short = Vec::new();
            for clip in &mut next.tracks[index].clips {
                if clip.end() <= start {
                    continue;
                }
                if clip.start >= end {
                    clip.start += delta;
                    continue;
                }
                let (from, to) = (map(clip.start), map(clip.end()));
                let duration = to - from;
                if duration < MIN_CLIP_DURATION {
                    short.push((clip.id, duration));
                    continue;
                }
                if clip.is_static() {
                    // Its keyframes stay at the moments they were set on.
                    let old_start = clip.start;
                    let local_wide = |ticks: i128| {
                        mapped(i128::from(old_start.ticks()) + ticks) - i128::from(from.ticks())
                    };
                    let local = |t: Time| narrow(local_wide(i128::from(t.ticks())));
                    if !clip.is_still() {
                        for marker in &mut clip.markers {
                            let origin = i128::from(clip.source_in.ticks());
                            marker.source_time = narrow(
                                origin
                                    + local_wide(i128::from(marker.source_time.ticks()) - origin),
                            );
                        }
                    }
                    for boundary in [start - old_start, end - old_start] {
                        clip.transform.split_motion_at(boundary);
                    }
                    clip.transform.map_times(local);
                    clip.audio.volume.map_times(local);
                    if let ClipSource::Annotation(annotation) = &mut clip.source {
                        for boundary in [start - old_start, end - old_start] {
                            annotation.split_at(boundary);
                        }
                        annotation.map_times(local);
                    }
                } else {
                    if let Some(group) = clip.sync_group {
                        let clock = (group, clip.start, clip.source_in, clip.speed);
                        clocks.entry(clock).or_default().push(clip.id);
                    }
                    let span = clip.source_span();
                    clip.speed =
                        speed_within_limits(span, duration).ok_or(EditError::SpeedOutOfRange)?;
                    spans.insert(clip.id, span);
                    // Clip-relative keyframe times scale like the range.
                    clip.transform.map_times(scale);
                    clip.audio.volume.map_times(scale);
                    if let ClipSource::Annotation(annotation) = &mut clip.source {
                        annotation.map_times(scale);
                    }
                }
                clip.start = from;
                clip.duration = duration;
            }
            shorts.push(short);
        }
        if overflow.get() {
            return Err(EditError::InvalidTime);
        }
        // Such a piece goes. Where its clip was split right next to it inside the range,
        // the part there plays on its media and takes it, so the media runs on at the
        // range's edge without a jump (the parts of a sync group take theirs together,
        // see `piece_takers`). Else the other part of its clip takes its time, as if the
        // clip had not been cut (a whole clip, or a piece that was that short before the
        // change, leaves a gap shorter than that).
        let taken = next.piece_takers(&indices, (start, end), &cuts, &shorts, &spans, map);
        for ((cuts, short), &index) in cuts.iter().zip(&shorts).zip(&indices) {
            let track = &mut next.tracks[index];
            for &(id, length) in short {
                let i = track.clips.iter().position(|c| c.id == id).expect("short");
                let piece = track.clips.remove(i);
                let other = |edge: Time| {
                    cuts.iter()
                        .find(|(at, left, right)| *at == edge && [*left, *right].contains(&id))
                        .map(|(_, left, right)| if *left == id { *right } else { *left })
                };
                let from = map(piece.start);
                let taker = taken.get(&id).copied();
                if let Some((part, speed)) = taker {
                    let edge = if other(start).is_some() {
                        Edge::Start
                    } else {
                        Edge::End
                    };
                    let part = track.clips.iter_mut().find(|c| c.id == part);
                    take_piece(part.expect("inside"), &piece, (from, length), speed, edge);
                }
                // The rest of its clip takes its time only when that plays no more media
                // than the piece did (`piece` still has its length from before the
                // change): a piece that was already shorter than a clip may be goes, as
                // a cut drops it (a gap shorter than that).
                let rest_takes = taker.is_none() && piece.duration >= MIN_CLIP_DURATION;
                if let Some(head) = other(start) {
                    // The end of a clip cut at the range start: the part after it took
                    // it, or its head plays on.
                    if rest_takes {
                        let head = track.clips.iter_mut().find(|c| c.id == head).expect("cut");
                        head.duration += length;
                        head.transitions.end = piece.transitions.end;
                        head.audio.fade_out = piece.audio.fade_out;
                    }
                } else if let Some(rest) = other(end) {
                    // The start of a clip cut at the range end: the part before it took
                    // it, or its rest starts earlier. The rest stays the clip it was.
                    let rest = track.clips.iter_mut().find(|c| c.id == rest).expect("cut");
                    rest.id = piece.id;
                    if rest_takes {
                        let new_start = rest.start - length;
                        rest.source_in = rest.source_time(new_start);
                        rest.rebase_animations(-length);
                        rest.start = new_start;
                        rest.duration += length;
                        rest.transitions.start = piece.transitions.start;
                        rest.audio.fade_in = piece.audio.fade_in;
                    }
                }
            }
            track.normalize();
        }
        next.share_clocks(clocks.into_values());
        if tracks.is_none() {
            for marker in &mut next.markers {
                marker.time = map(marker.time);
            }
            next.captions.map_times_with_breaks(map, &[start, end]);
            if overflow.get() {
                return Err(EditError::InvalidTime);
            }
            next.camera = self
                .camera
                .as_ref()
                .map(|camera| camera.speed_range(start, end, new))
                .transpose()?;
        }
        let new_links = next.separate_edit_links_at(start, &cut_links);
        cut_links.extend(new_links);
        let _ = next.separate_edit_links_at(start + new, &cut_links);
        // Recordings that packing moved in part follow their part on a magnetic track,
        // the pieces after the range too (new clips, which the guard does not know).
        next.follow_recordings(&cut, &[])?;
        // A sync group on two clocks where the range changed the tracks would lose
        // members: nothing changes instead.
        let mut group_clocks: HashMap<SyncGroupId, (Time, Time, Speed)> = HashMap::new();
        let apart = indices
            .iter()
            .flat_map(|index| &next.tracks[*index].clips)
            .any(|clip| {
                clip.sync_group.is_some_and(|group| {
                    let clock = (clip.start, clip.source_in, clip.speed);
                    *group_clocks.entry(group).or_insert(clock) != clock
                })
            });
        if apart {
            return Err(EditError::Overlap);
        }
        Ok(next)
    }

    /// Cuts a clip at an edge `at` of the range as [`Timeline::cut_at`] does, but keeps
    /// the part inside the range (after `at` when `inside_after`, else before it) however
    /// short it is: the range changes its length, so its length once mapped decides
    /// whether it stays a clip (see `piece_takers`). The part outside the range keeps its
    /// length and goes when it is shorter than a clip may be, as a cut drops it. Returns
    /// the id of the right-hand part when the clip was split.
    fn cut_at_range_edge(&mut self, id: ClipId, at: Time, inside_after: bool) -> Option<ClipId> {
        let r = self.find(id)?;
        let clip = &self.tracks[r.track].clips[r.index];
        let (head, tail) = (at - clip.start, clip.end() - at);
        let (outside, inside) = if inside_after {
            (head, tail)
        } else {
            (tail, head)
        };
        if inside >= MIN_CLIP_DURATION {
            return self.cut_at(id, at);
        }
        if outside >= MIN_CLIP_DURATION {
            // Not fitted here: the transitions of the piece inside are fitted to the
            // length the range gives it.
            return Some(self.split_clip(r, at));
        }
        self.keep_part(r, at, inside_after);
        None
    }

    /// Which pieces too short to stay clips (`shorts`, per track of `indices`, cut at
    /// the range's `start` and `end` as `cuts` say) the media clips inside the range
    /// next to them (`spans`: the media span each plays) take, as [`piece_fit`] allows:
    /// piece → (the part, the speed it then plays at). A part takes a piece at its start
    /// or at its end, not both. The members of a sync group inside the range take the
    /// pieces at their starts together, each one, and only onto one clock; the pieces
    /// of a sync group at the range end go together, so that the pieces after the range
    /// start together.
    fn piece_takers(
        &self,
        indices: &[usize],
        (start, end): (Time, Time),
        cuts: &[Vec<(Time, ClipId, ClipId)>],
        shorts: &[Vec<(ClipId, Time)>],
        spans: &HashMap<ClipId, Time>,
        map: impl Fn(Time) -> Time,
    ) -> HashMap<ClipId, (ClipId, Speed)> {
        /// A piece; the part next to it with the speed it would play both at (`None`:
        /// it cannot take it); the group deciding for it; the part's start and media
        /// time if it takes a piece at its start.
        struct Offer {
            piece: ClipId,
            part: Option<(ClipId, Speed)>,
            group: Option<SyncGroupId>,
            clock: (Time, Time),
        }
        let (mut at_start, mut at_end) = (Vec::new(), Vec::new());
        // The members of each sync group inside the range.
        let mut inside: HashMap<SyncGroupId, usize> = HashMap::new();
        for ((cuts, short), &index) in cuts.iter().zip(shorts).zip(indices) {
            let clips = &self.tracks[index].clips;
            for clip in clips.iter().filter(|clip| spans.contains_key(&clip.id)) {
                if let Some(group) = clip.sync_group {
                    *inside.entry(group).or_default() += 1;
                }
            }
            for &(id, length) in short {
                let i = clips.iter().position(|c| c.id == id).expect("short");
                let piece = &clips[i];
                let cut_at = |edge: Time| {
                    cuts.iter()
                        .any(|(at, left, right)| *at == edge && (*left == id || *right == id))
                };
                let (edge, part) = if cut_at(start) {
                    (Edge::Start, clips.get(i + 1))
                } else if cut_at(end) {
                    (Edge::End, i.checked_sub(1).map(|p| &clips[p]))
                } else {
                    continue;
                };
                let from = map(piece.start);
                let fit = part.and_then(|part| {
                    let span = *spans.get(&part.id)?;
                    Some((part.id, piece_fit(part, span, piece, (from, length), edge)?))
                });
                let offer = Offer {
                    piece: id,
                    part: fit,
                    group: match edge {
                        Edge::Start => part.and_then(|part| part.sync_group),
                        Edge::End => piece.sync_group,
                    },
                    clock: (from, piece.source_in),
                };
                match edge {
                    Edge::Start => at_start.push(offer),
                    Edge::End => at_end.push(offer),
                }
            }
        }
        // A group whose members cannot all take their pieces onto one clock takes none.
        let mut offered: HashMap<SyncGroupId, Vec<&Offer>> = HashMap::new();
        for offer in &at_start {
            if let Some(group) = offer.group {
                offered.entry(group).or_default().push(offer);
            }
        }
        let refused: HashSet<SyncGroupId> = offered
            .into_iter()
            .filter(|(group, offers)| {
                offers.len() != inside.get(group).copied().unwrap_or(0)
                    || offers
                        .iter()
                        .any(|offer| offer.part.is_none() || offer.clock != offers[0].clock)
            })
            .map(|(group, _)| group)
            .collect();
        let mut taken: HashMap<ClipId, (ClipId, Speed)> = HashMap::new();
        for offer in &at_start {
            if let Some(part) = offer.part
                && offer.group.is_none_or(|group| !refused.contains(&group))
            {
                taken.insert(offer.piece, part);
            }
        }
        // The pieces of a group at the range end go together, to parts that take none
        // at their start.
        let starters: HashSet<ClipId> = taken.values().map(|(part, _)| *part).collect();
        let fits = |offer: &Offer| offer.part.filter(|(part, _)| !starters.contains(part));
        let refused: HashSet<SyncGroupId> = at_end
            .iter()
            .filter(|offer| fits(offer).is_none())
            .filter_map(|offer| offer.group)
            .collect();
        for offer in &at_end {
            if let Some(part) = fits(offer)
                && offer.group.is_none_or(|group| !refused.contains(&group))
            {
                taken.insert(offer.piece, part);
            }
        }
        taken
    }
}

impl Timeline {
    /// Gives each set of `clips` (members of a sync group that played on one clock)
    /// that still play the same media time the slowest of their speeds. Each keeps its
    /// length: rounded down to 1 ppm, the speed that fits a clip's media span and length
    /// plays no more than that span, so a slower one does not either. They need not start
    /// together: packing may have moved a part on a magnetic track, and the others then
    /// follow it (see [`Timeline::follow_recordings`]).
    fn share_clocks(&mut self, clips: impl IntoIterator<Item = Vec<ClipId>>) {
        let positions = self.positions();
        for set in clips {
            let at: Vec<(usize, usize)> = set
                .iter()
                .filter_map(|id| positions.get(id).copied())
                .collect();
            let clip = |(track, index): &(usize, usize)| &self.tracks[*track].clips[*index];
            let Some(first) = at.first().map(clip) else {
                continue;
            };
            let source_in = first.source_in;
            if at.len() < 2 || at.iter().map(clip).any(|c| c.source_in != source_in) {
                continue;
            }
            let slowest = at.iter().map(clip).map(|c| c.speed).min().expect("two");
            for (track, index) in at {
                self.tracks[track].clips[index].speed = slowest;
            }
        }
    }
}

/// The speed that plays `span` of media in `duration`, when that lies within 0.1×–10×.
fn speed_within_limits(span: Time, duration: Time) -> Option<Speed> {
    let ppm = (i128::from(span.ticks()) * 1_000_000).div_euclid(i128::from(duration.ticks()));
    let limits = i128::from(Speed::MIN.ppm())..=i128::from(Speed::MAX.ppm());
    limits
        .contains(&ppm)
        .then(|| Speed::fitting(span, duration))
}

/// The speed at which `part`, a media clip inside the range playing `span` of media,
/// plays `piece` too: a piece cut off a clip at the range's edge and too short to stay
/// a clip (`length` long from `from` once mapped), whose media the part plays on right
/// after it (`Edge::Start`: the piece goes before the part's start) or right before it
/// (`Edge::End`: after its end). `None` when the part does not, when the piece has a
/// fade or a transition at the edge it shares with the part (the other part of its clip
/// keeps those), or when the speed would leave 0.1×–10×.
fn piece_fit(
    part: &Clip,
    span: Time,
    piece: &Clip,
    (from, length): (Time, Time),
    edge: Edge,
) -> Option<Speed> {
    // Give or take what rounding media times at the cuts may leave.
    let meets = |a: Time, b: Time| (a - b).abs() <= Time(2);
    let part_out = part.source_in + span;
    let plays_on = part.source == piece.source
        && match edge {
            Edge::Start => {
                part.start == from + length
                    && meets(part.source_in, piece.source_out())
                    && piece.transitions.end.is_none()
                    && piece.audio.fade_out == Time::ZERO
            }
            Edge::End => {
                part.end() == from
                    && meets(part_out, piece.source_in)
                    && piece.transitions.start.is_none()
                    && piece.audio.fade_in == Time::ZERO
            }
        };
    // The media from the first one's in point to the last one's out point.
    let span = match edge {
        Edge::Start => part_out - piece.source_in,
        Edge::End => piece.source_out() - part.source_in,
    };
    plays_on
        .then(|| speed_within_limits(span, part.duration + length))
        .flatten()
}

/// Gives `piece` (see [`piece_fit`]) to `part`, which then plays both at `speed`.
fn take_piece(
    part: &mut Clip,
    piece: &Clip,
    (from, length): (Time, Time),
    speed: Speed,
    edge: Edge,
) {
    if edge == Edge::Start {
        // Its keyframes stay where the range put them on the timeline.
        part.rebase_animations(-length);
        part.start = from;
        part.source_in = piece.source_in;
    }
    part.speed = speed;
    part.duration += length;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{Annotation, ShapeKind};
    use crate::transition::TransitionKind;

    const FPS30: FrameRate = FrameRate::FPS_30;

    fn s(seconds: f64) -> Time {
        Time::from_seconds(seconds)
    }

    fn x(factor: f64) -> Speed {
        Speed::from_factor(factor)
    }

    /// A clip of media `id` with a picture and sound, `len` seconds long.
    fn recording(id: u64, start: f64, duration: f64, source_in: f64, len: f64) -> Clip {
        Clip::new(
            s(start),
            s(duration),
            ClipSource::Media {
                media: MediaId(id),
                video_stream: Some(0),
                audio_stream: Some(1),
            },
            s(source_in),
            Some(s(len)),
        )
    }

    /// The microphone of a recording: an audio-only clip of the same media.
    fn microphone(id: u64, start: f64, duration: f64, source_in: f64, len: f64) -> Clip {
        Clip {
            source: ClipSource::Media {
                media: MediaId(id),
                video_stream: None,
                audio_stream: Some(2),
            },
            ..recording(id, start, duration, source_in, len)
        }
    }

    fn callout(start: f64, duration: f64) -> Clip {
        Clip::new(
            s(start),
            s(duration),
            ClipSource::Annotation(Box::new(Annotation::shape(
                ShapeKind::Rectangle,
                [255, 0, 0, 255],
            ))),
            Time::ZERO,
            None,
        )
    }

    /// (start, end) pairs of a track in seconds.
    fn layout(tl: &Timeline, track: usize) -> Vec<(f64, f64)> {
        tl.tracks[track]
            .clips
            .iter()
            .map(|c| (c.start.as_seconds(), c.end().as_seconds()))
            .collect()
    }

    fn markers(tl: &Timeline) -> Vec<f64> {
        tl.markers.iter().map(|m| m.time.as_seconds()).collect()
    }

    /// A screen recording with its microphone, a callout over part of it and a title
    /// after it; markers before, inside and after the range 2..6 s.
    fn sample() -> Timeline {
        let mut tl = Timeline::with_tracks(4);
        tl.insert_clip(0, recording(1, 0.0, 10.0, 1.0, 60.0))
            .unwrap();
        tl.insert_clip(1, microphone(1, 0.0, 10.0, 1.0, 60.0))
            .unwrap();
        tl.insert_clip(2, callout(3.0, 2.0)).unwrap();
        tl.insert_clip(3, callout(8.0, 1.0)).unwrap();
        for t in [1.0, 3.0, 6.0, 9.0] {
            tl.add_marker(s(t), "");
        }
        tl
    }

    #[test]
    fn a_faster_range_cuts_and_speeds_up_every_track() {
        let mut tl = sample();
        let range = tl.speed_range(s(2.0), s(6.0), x(2.0), None, None).unwrap();
        assert_eq!(range, (s(2.0), s(4.0)), "the new range");
        tl.validate().unwrap();
        for track in [0, 1] {
            assert_eq!(
                layout(&tl, track),
                [(0.0, 2.0), (2.0, 4.0), (4.0, 8.0)],
                "track {track}"
            );
            let clips = &tl.tracks[track].clips;
            assert_eq!(clips[0].speed, Speed::NORMAL);
            assert_eq!(clips[1].speed, x(2.0));
            assert_eq!(clips[2].speed, Speed::NORMAL);
            // The media plays on without a jump at either cut.
            assert_eq!(clips[1].source_in, clips[0].source_out());
            assert_eq!(clips[2].source_in, clips[1].source_out());
            assert_eq!(clips[1].source_span(), s(4.0));
        }
        assert_eq!(layout(&tl, 2), [(2.5, 3.5)], "inside: mapped");
        assert_eq!(layout(&tl, 3), [(6.0, 7.0)], "after: moved");
        assert_eq!(markers(&tl), [1.0, 2.5, 4.0, 7.0]);
    }

    #[test]
    fn a_slower_range_moves_later_material_out() {
        let mut tl = sample();
        let range = tl.speed_range(s(2.0), s(6.0), x(0.5), None, None).unwrap();
        assert_eq!(range, (s(2.0), s(10.0)));
        tl.validate().unwrap();
        assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 10.0), (10.0, 14.0)]);
        assert_eq!(tl.tracks[0].clips[1].speed, x(0.5));
        assert_eq!(layout(&tl, 2), [(4.0, 8.0)]);
        assert_eq!(layout(&tl, 3), [(12.0, 13.0)]);
        assert_eq!(markers(&tl), [1.0, 4.0, 10.0, 13.0]);
    }

    #[test]
    fn keyframes_scale_with_their_clip() {
        let mut tl = Timeline::with_tracks(1);
        let mut clip = recording(1, 2.0, 4.0, 0.0, 60.0);
        clip.transform.scale.set_at(s(1.0), 1.0, true);
        clip.transform.scale.set_at(s(3.0), 2.0, true);
        clip.audio.volume.set_at(s(2.0), 0.5, true);
        let id = tl.insert_clip(0, clip).unwrap();
        tl.speed_range(s(2.0), s(6.0), x(4.0), None, None).unwrap();
        let clip = tl.clip(id).unwrap();
        assert_eq!(clip.duration, s(1.0));
        let times: Vec<Time> = clip
            .transform
            .scale
            .keyframes
            .iter()
            .map(|k| k.time)
            .collect();
        assert_eq!(times, [s(0.25), s(0.75)]);
        assert_eq!(clip.audio.volume.keyframes[0].time, s(0.5));
        // Still on the same picture: half way through the zoom at the same media time.
        assert_eq!(clip.transform.scale.at(s(0.5)), 1.5);
    }

    #[test]
    fn stills_pictures_and_annotations_only_change_length() {
        let mut tl = Timeline::with_tracks(2);
        let mut still = recording(1, 2.0, 2.0, 5.0, 60.0);
        still.speed = Speed::STILL;
        if let ClipSource::Media { audio_stream, .. } = &mut still.source {
            *audio_stream = None;
        }
        let still = tl.insert_clip(0, still).unwrap();
        let title = tl.insert_clip(1, callout(2.0, 4.0)).unwrap();
        tl.speed_range(s(2.0), s(6.0), x(2.0), None, None).unwrap();
        tl.validate().unwrap();
        let still = tl.clip(still).unwrap();
        assert!(still.is_still());
        assert_eq!((still.start, still.duration), (s(2.0), s(1.0)));
        assert_eq!(still.source_in, s(5.0), "the same frame");
        let title = tl.clip(title).unwrap();
        assert_eq!((title.start, title.duration), (s(2.0), s(2.0)));
        assert_eq!(title.speed, Speed::NORMAL);
    }

    #[test]
    fn speeds_beyond_the_limits_change_nothing() {
        let mut tl = sample();
        let r = tl.find(tl.tracks[0].clips[0].id).unwrap();
        tl.tracks[r.track].clips[r.index].speed = x(8.0);
        tl.tracks[r.track].clips[r.index].duration = s(5.0);
        let before = tl.clone();
        assert_eq!(
            tl.speed_range(s(1.0), s(3.0), x(2.0), None, None),
            Err(EditError::SpeedOutOfRange)
        );
        assert_eq!(tl, before, "unchanged");
        assert_eq!(
            tl.speed_range(s(1.0), s(3.0), Speed::STILL, None, None),
            Err(EditError::SpeedOutOfRange)
        );
        assert_eq!(
            tl.speed_range(s(3.0), s(3.0), x(2.0), None, None),
            Err(EditError::InvalidTime)
        );
        assert_eq!(
            tl.speed_range(s(1.0), s(3.0), Speed::NORMAL, None, None),
            Err(EditError::Nothing)
        );
        // Slowing the clip down within its range is fine.
        tl.speed_range(s(1.0), s(3.0), x(0.25), None, None).unwrap();
        tl.validate().unwrap();
        assert_eq!(tl.tracks[0].clips[1].speed, x(2.0));
    }

    #[test]
    fn the_new_range_ends_on_a_frame() {
        let mut tl = sample();
        let (start, end) = tl
            .speed_range(s(2.0), s(3.0), x(7.0), Some(FPS30), None)
            .unwrap();
        assert_eq!(start, s(2.0));
        assert_eq!(
            end,
            s(2.0) + FPS30.frame_duration() * 4,
            "1/7 s is 4.3 frames"
        );
        tl.validate().unwrap();
        let fast = &tl.tracks[0].clips[1];
        assert_eq!(fast.end(), end);
        // The media range is kept to within a part per million.
        assert!((fast.source_span() - s(1.0)).abs() <= Time(705));
        assert!(fast.source_span() <= s(1.0));
        // Never shorter than a frame.
        let mut tl = Timeline::with_tracks(1);
        tl.insert_clip(0, callout(0.0, 5.0)).unwrap();
        let (_, end) = tl
            .speed_range(s(2.0), s(2.0) + Time(1_000_000), x(10.0), Some(FPS30), None)
            .unwrap();
        assert_eq!(end, s(2.0) + FPS30.frame_duration());
        let longer = end - (s(2.0) + Time(1_000_000));
        assert_eq!(layout(&tl, 0), [(0.0, (s(5.0) + longer).as_seconds())]);
        tl.validate().unwrap();
    }

    #[test]
    fn locked_and_chosen_tracks() {
        let mut tl = sample();
        tl.tracks[1].locked = true;
        tl.speed_range(s(2.0), s(6.0), x(2.0), None, None).unwrap();
        assert_eq!(layout(&tl, 1), [(0.0, 10.0)], "locked: untouched");
        assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 4.0), (4.0, 8.0)]);
        let mut tl = sample();
        tl.speed_range(s(2.0), s(6.0), x(2.0), None, Some(&[0]))
            .unwrap();
        assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 4.0), (4.0, 8.0)]);
        assert_eq!(layout(&tl, 1), [(0.0, 10.0)], "not chosen");
        assert_eq!(layout(&tl, 3), [(8.0, 9.0)], "not chosen");
    }

    fn background(start: f64, duration: f64) -> Clip {
        Clip::new(
            s(start),
            s(duration),
            ClipSource::Background(crate::background::Background::new(
                crate::background::BackgroundKind::Flow,
            )),
            Time::ZERO,
            None,
        )
    }

    #[test]
    fn static_clips_across_the_range_edges_stretch_without_a_jump() {
        // An animated background under a recording, a callout across the range start
        // and one across its end, each with keyframes before, in and after the range.
        let mut tl = Timeline::with_tracks(4);
        let backdrop = tl.insert_clip(0, background(0.0, 30.0)).unwrap();
        tl.insert_clip(1, recording(1, 0.0, 30.0, 0.0, 60.0))
            .unwrap();
        let mut early = callout(3.0, 15.0);
        for (t, value) in [(1.0, 1.0), (5.0, 0.5), (14.0, 0.0)] {
            early.transform.opacity.set_at(s(t), value, true);
        }
        let early = tl.insert_clip(2, early).unwrap();
        let mut late = callout(12.0, 8.0);
        late.transform.opacity.set_at(s(1.0), 0.5, true);
        late.transform.opacity.set_at(s(6.0), 1.0, true);
        let late = tl.insert_clip(3, late).unwrap();
        let before = tl.clone();
        tl.speed_range(s(5.0), s(15.0), x(2.0), Some(FPS30), None)
            .unwrap();
        tl.validate().unwrap();
        assert_eq!(layout(&tl, 0), [(0.0, 25.0)], "the background stays whole");
        assert_eq!(tl.clip(backdrop).unwrap().source_in, Time::ZERO);
        // Its procedural time runs on without a jump at the new range end.
        let shown = |t: f64| tl.tracks[0].clip_at(s(t)).unwrap().source_time(s(t));
        assert!(shown(10.0) - shown(9.999) < s(0.01));
        assert_eq!(layout(&tl, 2), [(3.0, 13.0)]);
        assert_eq!(layout(&tl, 3), [(8.5, 15.0)]);
        // Every keyframe stays over the moment of the recording it was set on.
        let media_at = |tl: &Timeline, t: Time| tl.tracks[1].clip_at(t).unwrap().source_time(t);
        for id in [early, late] {
            let (old, new) = (before.clip(id).unwrap(), tl.clip(id).unwrap());
            let (old_keys, new_keys) = (
                &old.transform.opacity.keyframes,
                &new.transform.opacity.keyframes,
            );
            assert_eq!(old_keys.len(), new_keys.len());
            for (a, b) in old_keys.iter().zip(new_keys) {
                assert_eq!(a.value, b.value);
                assert_eq!(
                    media_at(&tl, new.start + b.time),
                    media_at(&before, old.start + a.time),
                    "{id:?} {:?}",
                    a.time
                );
            }
        }
        // Slower, the same holds.
        let mut tl = before.clone();
        tl.speed_range(s(5.0), s(15.0), x(0.5), Some(FPS30), None)
            .unwrap();
        assert_eq!(layout(&tl, 0), [(0.0, 40.0)]);
        let shown = |t: f64| tl.tracks[0].clip_at(s(t)).unwrap().source_time(s(t));
        assert!(shown(25.0) - shown(24.999) < s(0.01));
        tl.validate().unwrap();
    }

    #[test]
    fn short_pieces_at_the_range_edges_stay_with_their_clip() {
        // A recording starts 3.3 ms before the range end: at 4× that piece would last
        // less than a millisecond, so it goes with the rest of its clip.
        let mut tl = Timeline::with_tracks(3);
        let first = Time::from_millis(10_030);
        tl.insert_clip(
            0,
            Clip {
                duration: first,
                ..recording(1, 0.0, 1.0, 0.0, 60.0)
            },
        )
        .unwrap();
        let b = tl
            .insert_clip(
                0,
                Clip {
                    start: first,
                    ..recording(2, 0.0, 5.0, 30.0, 60.0)
                },
            )
            .unwrap();
        // Mirrored at the range start: a recording that ends 3 ms after it.
        let c = tl
            .insert_clip(
                1,
                Clip {
                    duration: s(5.003),
                    ..recording(3, 0.0, 1.0, 0.0, 60.0)
                },
            )
            .unwrap();
        tl.insert_clip(1, recording(5, 5.003, 7.0, 0.0, 60.0))
            .unwrap();
        // And a clip of 2 ms inside the range.
        tl.insert_clip(
            2,
            Clip {
                start: s(7.0),
                duration: Time::from_millis(2),
                ..recording(4, 0.0, 1.0, 0.0, 60.0)
            },
        )
        .unwrap();
        let before = tl.clone();
        let end = FPS30.time_of_frame(301);
        let (_, new_end) = tl
            .speed_range(s(5.0), end, x(4.0), Some(FPS30), None)
            .unwrap();
        tl.validate().unwrap();
        let delta = new_end - end;
        // Outside the range every moment shows what it showed before.
        for id in [b, c] {
            let (old, new) = (before.clip(id).unwrap(), tl.clip(id).unwrap());
            assert_eq!(new.speed, Speed::NORMAL, "{id:?}");
            let outside = if id == b {
                [new_end, new_end + s(1.0), new.end() - Time(1)]
            } else {
                [Time::ZERO, s(2.0), s(5.0) - Time(1)]
            };
            for t in outside {
                let then = if t >= new_end { t - delta } else { t };
                assert_eq!(new.source_time(t), old.source_time(then), "{id:?} {t:?}");
            }
        }
        // No gap where the pieces went.
        for track in [0, 1] {
            let clips = &tl.tracks[track].clips;
            assert_eq!(clips.len(), 3, "track {track}");
            assert!(clips.windows(2).all(|p| p[0].end() == p[1].start));
        }
        assert_eq!(tl.tracks[0].clips[2].id, b);
        assert_eq!(tl.tracks[1].clips[0].id, c);
        assert!(tl.tracks[2].clips.is_empty(), "the 2 ms clip is gone");
    }

    #[test]
    fn short_pieces_go_to_the_part_playing_on_their_media() {
        // A recording split 9.5 ms after the range start (or before its end): at 10×
        // the piece of it inside the range would last 0.95 ms. The part after it (or
        // before it) inside the range plays on its media, so it takes the piece: the
        // media runs on without a jump at the range's edges, at the range's speed.
        // The same at 1.37× five times as fast (the piece lasts 0.9 ms), where media
        // times at the cuts are rounded.
        let fps60 = FrameRate::FPS_60;
        for (speed, factor, piece) in [(1.0, 10.0, 0.0095), (1.37, 5.0, 0.0045)] {
            let new_end = 2.0 + 2.0 / factor;
            for split in [2.0 + piece, 4.0 - piece] {
                let mut tl = Timeline::with_tracks(1);
                let mut clip = recording(1, 0.0, 9.0, 0.0, 60.0);
                clip.speed = x(speed);
                let whole = tl.insert_clip(0, clip).unwrap();
                tl.split(&[whole], s(split)).unwrap();
                let before = tl.clone();
                let range = tl
                    .speed_range(s(2.0), s(4.0), x(factor), Some(fps60), None)
                    .unwrap();
                assert_eq!(range, (s(2.0), s(new_end)));
                tl.validate().unwrap();
                let clips = &tl.tracks[0].clips;
                assert_eq!(
                    layout(&tl, 0),
                    [(0.0, 2.0), (2.0, new_end), (new_end, new_end + 5.0)],
                    "{split}"
                );
                let what = format!("{speed}× split at {split}");
                assert_eq!(clips[1].source_in, clips[0].source_out(), "{what}");
                let gap = clips[2].source_in - clips[1].source_out();
                assert!(gap.abs() < Time(1_000), "{what}: {gap:?}");
                assert!(
                    (clips[1].speed.factor() - speed * factor).abs() < 1e-3,
                    "{what}"
                );
                // The recording's media is all there, the parts outside the range as
                // they were.
                let old = &before.tracks[0].clips;
                assert_eq!(clips[0].source_in, old[0].source_in, "{what}");
                assert_eq!(clips[2].source_out(), old[1].source_out(), "{what}");
                assert_eq!(clips[0].id, whole);
            }
        }
    }

    #[test]
    fn pieces_shorter_than_a_clip_before_the_change_stay_when_it_makes_them_longer() {
        // A clip split at 2 s; the range starts (or ends) 0.5 ms away from the cut, so
        // 0.5 ms of a half lies in it. Slowed down to 1/8 that piece lasts 4 ms and stays
        // a clip; twice as fast it lasts 0.25 ms and goes to the other half in the range.
        // Either way the media plays on without a gap and none of it is lost.
        for (from, to) in [(1.9995, 3.0), (1.0, 2.0005)] {
            for factor in [0.125, 2.0] {
                let mut tl = Timeline::with_tracks(1);
                let whole = tl.insert_clip(0, recording(1, 0.0, 4.0, 0.0, 4.0)).unwrap();
                tl.split(&[whole], s(2.0)).unwrap();
                tl.speed_range(s(from), s(to), x(factor), None, None)
                    .unwrap();
                tl.validate().unwrap();
                let clips = &tl.tracks[0].clips;
                let what = format!("{factor}× of {from}..{to}");
                for pair in clips.windows(2) {
                    assert_eq!(pair[0].end(), pair[1].start, "{what}: {clips:?}");
                    let jump = pair[1].source_in - pair[0].source_out();
                    assert!(jump.abs() <= Time(2), "{what}: {jump:?}");
                }
                assert_eq!(clips[0].source_in, Time::ZERO, "{what}");
                assert_eq!(clips.last().unwrap().source_out(), s(4.0), "{what}");
            }
        }
    }

    #[test]
    fn pieces_too_short_before_and_after_the_change_go() {
        // A clip played to the end of its media reaches two ticks into the range: slowed
        // to half its speed that piece lasts four ticks, still too short to be a clip,
        // and no part in the range takes it. It goes, as a cut drops it: the rest of its
        // clip playing on in its place would read past the media.
        let len = s(2.0) + Time(2);
        let mut tl = Timeline::with_tracks(1);
        let clip = Clip {
            duration: len,
            source_len: Some(len),
            ..recording(1, 0.0, 1.0, 0.0, 1.0)
        };
        let id = tl.insert_clip(0, clip).unwrap();
        tl.speed_range(s(2.0), s(3.0), x(0.5), None, None).unwrap();
        tl.validate().unwrap();
        assert_eq!(layout(&tl, 0), [(0.0, 2.0)]);
        let clip = tl.clip(id).unwrap();
        assert!(clip.duration <= clip.max_duration().unwrap());
    }

    #[test]
    fn snapped_range_ends_keep_the_speeds_within_the_limits() {
        // 8× of 11 frames is 1.375 frames: one frame would play 11×, two play 5.5×.
        for frames in [11, 12] {
            let mut tl = Timeline::with_tracks(1);
            tl.insert_clip(0, recording(1, 0.0, 20.0, 0.0, 60.0))
                .unwrap();
            let (start, end) = tl
                .speed_range(
                    s(5.0),
                    s(5.0) + FPS30.frame_duration() * frames,
                    x(8.0),
                    Some(FPS30),
                    None,
                )
                .unwrap();
            assert_eq!(end - start, FPS30.frame_duration() * 2, "{frames}");
            tl.validate().unwrap();
            assert_eq!(tl.tracks[0].clips[1].end(), end);
        }
        // When no frame keeps every clip within the limits, nothing changes.
        let mut tl = Timeline::with_tracks(1);
        let mut fast = recording(1, 0.0, 2.0, 0.0, 60.0);
        fast.speed = x(8.0);
        tl.insert_clip(0, fast).unwrap();
        let before = tl.clone();
        assert_eq!(
            tl.speed_range(s(0.5), s(1.5), x(2.0), Some(FPS30), None),
            Err(EditError::SpeedOutOfRange)
        );
        assert_eq!(tl, before);
    }

    #[test]
    fn random_ranges_keep_what_lies_outside_them() {
        // xorshift64*, deterministic.
        let mut state = 0x5eed_0f5a_7e11_9a3e_u64;
        let mut next = move |n: u64| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d) % n.max(1)
        };
        let grids = [FPS30, FrameRate::FPS_29_97, FrameRate::FPS_23_976];
        let mut done = 0;
        for case in 0..2_000 {
            let mut tl = Timeline::with_tracks(3);
            for track in 0..3 {
                let mut t = Time::from_millis(next(500) as i64);
                for _ in 0..1 + next(4) {
                    // Arbitrary lengths, as recordings have.
                    let duration = Time::from_millis(1 + next(6_000) as i64);
                    let clip = match next(4) {
                        0 => callout(0.0, 1.0),
                        1 => background(0.0, 1.0),
                        _ => recording(1 + next(3), 0.0, 1.0, next(20) as f64, 60.0),
                    };
                    tl.insert_clip(
                        track,
                        Clip {
                            start: t,
                            duration,
                            ..clip
                        },
                    )
                    .unwrap();
                    t += duration + Time::from_millis([0, 0, 3, 700][next(4) as usize]);
                }
                if next(4) == 0 {
                    tl.set_magnetic(track, true).unwrap();
                }
            }
            let start = Time::from_millis(next(8_000) as i64);
            let end = start + Time::from_millis(1 + next(6_000) as i64);
            let factor = Speed::from_ppm(100_000 + next(9_900_001) as u32);
            let grid = (next(4) != 0).then(|| grids[next(3) as usize]);
            let before = tl.clone();
            let (new_start, new_end) = match tl.speed_range(start, end, factor, grid, None) {
                Ok(range) => range,
                Err(err) => {
                    assert!(
                        matches!(err, EditError::SpeedOutOfRange | EditError::Nothing),
                        "case {case}: {err:?}"
                    );
                    assert_eq!(tl, before);
                    continue;
                }
            };
            done += 1;
            assert_eq!(new_start, start);
            if let Err(problem) = tl.validate() {
                panic!("case {case}: {problem}");
            }
            // Outside the range every moment of a track that is not packed shows what
            // it showed before (a millisecond off the edges, which cuts may drop).
            let delta = new_end - end;
            let near = |t: Time, edge: Time| (t - edge).abs() < Time::from_millis(1);
            for track in (0..3).filter(|i| !before.tracks[*i].magnetic) {
                for k in 0..200 {
                    let t = Time::from_millis(k * 75);
                    if (start <= t && t < end) || near(t, start) || near(t, end) {
                        continue;
                    }
                    let now = if t < start { t } else { t + delta };
                    let shown = |tl: &Timeline, t: Time| {
                        tl.tracks[track]
                            .clip_at(t)
                            .map(|c| (c.source.media_id(), c.is_static(), c.source_time(t)))
                    };
                    match (shown(&before, t), shown(&tl, now)) {
                        (Some((media, false, a)), Some((same, false, b))) => {
                            assert_eq!(media, same, "case {case} track {track} {t:?}");
                            assert!((a - b).abs() <= Time(1), "case {case} track {track} {t:?}");
                        }
                        (Some((_, true, _)), Some((_, true, _))) | (None, None) => {}
                        other => panic!("case {case} track {track} {t:?}: {other:?}"),
                    }
                }
            }
        }
        assert!(done > 1_000, "{done}");
    }

    #[test]
    fn magnetic_tracks_and_transitions_stay_consistent() {
        let mut tl = Timeline::with_tracks(1);
        tl.tracks[0].magnetic = true;
        let fade = Some(Transition {
            easing: None,
            kind: TransitionKind::Fade,
            duration: s(1.0),
        });
        let mut first = recording(1, 0.0, 4.0, 0.0, 60.0);
        first.transitions.end = fade;
        let mut second = recording(2, 4.0, 4.0, 0.0, 60.0);
        second.transitions.start = fade;
        tl.insert_clip(0, first).unwrap();
        tl.insert_clip(0, second).unwrap();
        tl.speed_range(s(3.0), s(5.0), x(2.0), None, None).unwrap();
        tl.validate().unwrap();
        assert_eq!(
            layout(&tl, 0),
            [(0.0, 3.0), (3.0, 3.5), (3.5, 4.0), (4.0, 7.0)]
        );
        // The cuts take no transition; the outer ones stay.
        let clips = &tl.tracks[0].clips;
        assert!(clips[0].transitions.end.is_none());
        assert!(clips[1].transitions.start.is_none());
        assert_eq!(clips[1].transitions.end, clips[2].transitions.start);
        assert!(clips[1].transitions.end.is_some());
    }
}
