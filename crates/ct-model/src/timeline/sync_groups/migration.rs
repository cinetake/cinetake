//! The grouping rule of project versions up to 8, frozen: older files say which clips are
//! edited together only through their links and positions. Used once, when such a file
//! is loaded.
//!
//! Parts played in sync when they started together at the same media time and speed and
//! either were as long or the shorter one was not cut: no other piece of its part that
//! starts later in the media plays media after its end (a piece that starts as early
//! and replays its media does not cut it). So a webcam file a frame longer or shorter,
//! a file that stopped early or a tail trimmed by an older build keeps its recording,
//! while half of a part cut alone (on a locked track, or by an older build) never takes
//! whole parts along, which also play its other half. A group never grows through a
//! part in sync with two parts that are not in sync with each other: then only parts of
//! equal length stay together.

use std::cmp::Ordering;

use super::*;

/// The pieces of one part of a recording: its link and the streams it plays.
type PartKey = (LinkId, MediaId, Option<usize>, Option<usize>);

fn part_key(clip: &Clip) -> Option<PartKey> {
    match clip.source {
        ClipSource::Media {
            media,
            video_stream,
            audio_stream,
        } => Some((clip.link?, media, video_stream, audio_stream)),
        _ => None,
    }
}

/// Whether `clip` was edited with the other parts of its recording: it has a link, no
/// explicit edit link (which couples clips instead) and was not unlinked.
fn was_recording_part(clip: &Clip) -> bool {
    clip.link.is_some() && clip.edit_link.is_none() && !clip.auto_sync_disabled
}

/// The media each part of a recording plays anywhere (stills play none): per part, the
/// media in points of its pieces in order, and the latest media out point of the
/// pieces from each of them on.
struct PieceMedia(HashMap<PartKey, (Vec<Time>, Vec<Time>)>);

impl PieceMedia {
    fn of(pieces: &[&Clip]) -> Self {
        let mut spans: HashMap<PartKey, Vec<(Time, Time)>> = HashMap::new();
        for clip in pieces.iter().filter(|clip| !clip.is_still()) {
            if let Some(key) = part_key(clip) {
                spans
                    .entry(key)
                    .or_default()
                    .push((clip.source_in, clip.source_out()));
            }
        }
        let parts = spans
            .into_iter()
            .map(|(key, mut spans)| {
                spans.sort();
                let ins = spans.iter().map(|(media_in, _)| *media_in).collect();
                let mut latest: Vec<Time> = spans.iter().map(|(_, out)| *out).collect();
                for i in (0..latest.len().saturating_sub(1)).rev() {
                    latest[i] = latest[i].max(latest[i + 1]);
                }
                (key, (ins, latest))
            })
            .collect();
        Self(parts)
    }

    /// Whether another piece of `clip`'s part goes on where it was cut: one that starts
    /// later in the media plays media after `clip`'s end. A piece that starts as early
    /// and plays its media too (a half lengthened to replay what the other half plays)
    /// does not cut it.
    fn is_cut(&self, clip: &Clip) -> bool {
        let Some((ins, latest)) = part_key(clip).and_then(|key| self.0.get(&key)) else {
            return false;
        };
        let later = ins.partition_point(|media_in| *media_in <= clip.source_in);
        latest
            .get(later)
            .is_some_and(|out| *out > clip.source_out())
    }
}

/// The parts among `parts` (see [`was_recording_part`]) that play in sync, in the order
/// of `parts`; only groups of at least two. `pieces` holds every clip that may play the
/// rest of a cut part.
fn recording_groups_of(parts: &[&Clip], pieces: &[&Clip]) -> Vec<Vec<ClipId>> {
    // In sync, they start together at the same media time and speed.
    type Clock = (LinkId, Time, Time, Speed);
    let mut clocks: HashMap<Clock, Vec<&Clip>> = HashMap::new();
    let mut order: Vec<Clock> = Vec::new();
    for clip in parts {
        let Some(link) = clip.link else { continue };
        let clock = (link, clip.start, clip.source_in, clip.speed);
        let same = clocks.entry(clock).or_default();
        if same.is_empty() {
            order.push(clock);
        }
        same.push(clip);
    }
    let mut media = None;
    let mut groups = Vec::new();
    for clock in &order {
        let clips = &clocks[clock];
        if clips.len() < 2 {
            continue;
        }
        if clips.iter().all(|clip| clip.duration == clips[0].duration) {
            groups.push(clips.iter().map(|clip| clip.id).collect());
            continue;
        }
        let media = media.get_or_insert_with(|| PieceMedia::of(pieces));
        let cut: Vec<bool> = clips.iter().map(|clip| media.is_cut(clip)).collect();
        groups.extend(in_sync_sets(clips, |i, j| {
            match clips[i].duration.cmp(&clips[j].duration) {
                Ordering::Equal => true,
                Ordering::Less => !cut[i],
                Ordering::Greater => !cut[j],
            }
        }));
    }
    groups
}

/// The sets of at least two `clips` that `in_sync` (by index) connects pair by pair. A
/// set holding two clips that are not in sync with each other falls apart into its
/// clips of equal length.
fn in_sync_sets(clips: &[&Clip], in_sync: impl Fn(usize, usize) -> bool) -> Vec<Vec<ClipId>> {
    let mut set: Vec<usize> = (0..clips.len()).collect();
    for i in 0..clips.len() {
        for j in i + 1..clips.len() {
            if set[i] != set[j] && in_sync(i, j) {
                let (kept, merged) = (set[i], set[j]);
                for s in set.iter_mut().filter(|s| **s == merged) {
                    *s = kept;
                }
            }
        }
    }
    let mut sets = Vec::new();
    let mut done = vec![false; clips.len()];
    for i in 0..clips.len() {
        if done[i] {
            continue;
        }
        let members: Vec<usize> = (i..clips.len()).filter(|j| set[*j] == set[i]).collect();
        let whole = members
            .iter()
            .all(|a| members.iter().all(|b| a == b || in_sync(*a, *b)));
        for &a in &members {
            if done[a] {
                continue;
            }
            let same: Vec<usize> = members
                .iter()
                .copied()
                .filter(|b| !done[*b] && (whole || clips[*b].duration == clips[a].duration))
                .collect();
            for b in &same {
                done[*b] = true;
            }
            if same.len() > 1 {
                sets.push(same.iter().map(|b| clips[*b].id).collect());
            }
        }
    }
    sets
}

impl Timeline {
    /// Gives the clips of a file of version 8 or older the sync groups that version
    /// derived from their links (see the module documentation), here and in every
    /// nested Group timeline. Parts on locked tracks are grouped too: a lock never
    /// decides membership any more.
    pub(crate) fn assign_sync_groups_from_links(&mut self) {
        fn visit(timeline: &mut Timeline, depth: usize) {
            // A file of that version cannot hold any.
            for clip in timeline.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                clip.sync_group = None;
            }
            let groups = {
                let pieces: Vec<&Clip> = timeline.tracks.iter().flat_map(|t| &t.clips).collect();
                let parts: Vec<&Clip> = pieces
                    .iter()
                    .copied()
                    .filter(|clip| was_recording_part(clip))
                    .collect();
                recording_groups_of(&parts, &pieces)
            };
            let positions = timeline.positions();
            for group in groups {
                let id = timeline.new_sync_group_id();
                for clip in group {
                    let (t, i) = positions[&clip];
                    timeline.tracks[t].clips[i].sync_group = Some(id);
                }
            }
            if depth >= MAX_GROUP_DEPTH {
                return;
            }
            for clip in timeline.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                if let ClipSource::Group(group) = &mut clip.source {
                    visit(&mut group.timeline, depth + 1);
                }
            }
        }
        visit(self, 0);
    }
}
