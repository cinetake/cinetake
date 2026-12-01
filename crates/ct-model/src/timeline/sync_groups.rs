//! Saved sync groups (SPEC R11 with E5): the parts of a recording, the stills one Freeze
//! Frame or Hold First Frame made of them and a sound detached from one of them play on
//! one clock and are edited as one. Which clips belong together is saved on the clips
//! ([`Clip::sync_group`]) and decided by the edit that changes it, in the same undo
//! step; it is never read again from where the clips lie (files of version 8 and older
//! aside, see the `migration` module):
//!
//! - every member of a group starts at the same time, media time and speed; lengths may
//!   differ (a webcam file a frame longer, a file that stopped early, a tail trimmed);
//! - a cut gives the right-hand pieces of a group a group of their own, and members
//!   that cross the cut uncut (on a locked or unchosen track, or a sound a magnetic
//!   track keeps playing) leave it ([`Timeline::separate_sync_groups_at`]);
//! - after every edit, members it left on another clock leave their group, and a group
//!   of one is none ([`Timeline::settle_sync_groups`]);
//! - a clip inserted with a recording's link on its clock joins its group
//!   ([`Timeline::adopt_into_sync_group`]).
//!
//! Locks never change membership by themselves: a member on a locked track keeps its
//! group but takes nothing along and is not taken along, and leaves at the edit that
//! leaves it on another clock or uncut. End trims change no clock, so they never take a
//! member out. Unlink takes clips out of their groups; nothing puts a clip back.

use std::collections::{HashMap, HashSet};

use super::*;

mod migration;

/// What a member plays when: its start, media time and speed.
pub(super) type Clock = (Time, Time, Speed);

pub(super) fn clock(clip: &Clip) -> Clock {
    (clip.start, clip.source_in, clip.speed)
}

/// Whether `clip` crosses `at` far enough on both sides to be cut there (as `split`
/// cuts).
fn crosses(clip: &Clip, at: Time) -> bool {
    clip.start + MIN_CLIP_DURATION <= at && at + MIN_CLIP_DURATION <= clip.end()
}

impl Timeline {
    /// Whether a clip belongs to a sync group.
    pub(super) fn has_sync_groups(&self) -> bool {
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| clip.sync_group.is_some())
    }

    /// The members on unlocked tracks of each sync group that has two or more of them,
    /// in timeline order of their first member: what edits take along and follow.
    pub(super) fn sync_groups(&self) -> Vec<Vec<ClipId>> {
        let mut index: HashMap<SyncGroupId, usize> = HashMap::new();
        let mut groups: Vec<Vec<ClipId>> = Vec::new();
        for track in self.tracks.iter().filter(|track| !track.locked) {
            for clip in &track.clips {
                let Some(group) = clip.sync_group else {
                    continue;
                };
                let i = *index.entry(group).or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
                groups[i].push(clip.id);
            }
        }
        groups.retain(|group| group.len() > 1);
        groups
    }

    /// `ids` with every clip edited with them: their explicit edit partners (E13, on any
    /// track, including locked ones: callers refuse those) and the members of their sync
    /// groups on unlocked tracks, taken as far as these reach (a sync group member's edit
    /// partners, their groups, …): what clip edits (cut, delete, ripple delete, move,
    /// trim, copy) act on. A sync group is reached only through a member on an unlocked
    /// track, so a clip on a locked track takes no member of its own group along by
    /// itself. Selecting a part selects it alone; the edit takes the recording along.
    /// `ids` come first (once each), the others follow in timeline order.
    pub fn edit_group_ids(&self, ids: &[ClipId]) -> Vec<ClipId> {
        let mut seen: HashSet<ClipId> = HashSet::with_capacity(ids.len());
        let mut result: Vec<ClipId> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
        // What couples each clip: its edit link, and its sync group on an unlocked track.
        let mut couplings: HashMap<ClipId, (Option<EditLinkId>, Option<SyncGroupId>)> =
            HashMap::new();
        let mut by_link: HashMap<EditLinkId, Vec<ClipId>> = HashMap::new();
        let mut by_group: HashMap<SyncGroupId, Vec<ClipId>> = HashMap::new();
        for track in &self.tracks {
            for clip in &track.clips {
                let group = clip.sync_group.filter(|_| !track.locked);
                if clip.edit_link.is_none() && group.is_none() {
                    continue;
                }
                couplings.insert(clip.id, (clip.edit_link, group));
                if let Some(link) = clip.edit_link {
                    by_link.entry(link).or_default().push(clip.id);
                }
                if let Some(group) = group {
                    by_group.entry(group).or_default().push(clip.id);
                }
            }
        }
        let given = seen.clone();
        let (mut links, mut groups) = (HashSet::new(), HashSet::new());
        let mut queue = result.clone();
        while let Some(id) = queue.pop() {
            let Some((link, group)) = couplings.get(&id) else {
                continue;
            };
            let mut reached = Vec::new();
            if let Some(link) = link
                && links.insert(*link)
            {
                reached.extend(&by_link[link]);
            }
            if let Some(group) = group
                && groups.insert(*group)
            {
                reached.extend(&by_group[group]);
            }
            queue.extend(reached.into_iter().filter(|id| seen.insert(*id)));
        }
        if seen.len() > given.len() {
            result.extend(
                self.tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .map(|clip| clip.id)
                    .filter(|id| seen.contains(id) && !given.contains(id)),
            );
        }
        result
    }

    /// After cuts at `at` that made the right-hand pieces `rights` (`split_clip`,
    /// `cut_at`): the right-hand pieces of each sync group get a group of their own (one
    /// new id per group, in the order of `rights`), and the members of those groups that
    /// still cross `at` (not cut: on a locked or unchosen track, or a sound a magnetic
    /// track keeps playing) leave them together, under one new id per group (timeline
    /// order). Members that end before `at`, or cross it by less than a clip may be
    /// long, stay with the left-hand pieces. Lone members are settled later (see
    /// [`Timeline::settle_sync_groups`]).
    pub(super) fn separate_sync_groups_at(&mut self, at: Time, rights: &[ClipId]) {
        if rights.is_empty() {
            return;
        }
        let right_set: HashSet<ClipId> = rights.iter().copied().collect();
        let mut group_of: HashMap<ClipId, SyncGroupId> = HashMap::new();
        let mut crossing: Vec<(usize, usize, SyncGroupId)> = Vec::new();
        for (t, track) in self.tracks.iter().enumerate() {
            for (i, clip) in track.clips.iter().enumerate() {
                let Some(group) = clip.sync_group else {
                    continue;
                };
                if right_set.contains(&clip.id) {
                    group_of.insert(clip.id, group);
                } else if crosses(clip, at) {
                    crossing.push((t, i, group));
                }
            }
        }
        let mut right_ids: HashMap<SyncGroupId, SyncGroupId> = HashMap::new();
        for id in rights {
            if let Some(group) = group_of.get(id)
                && !right_ids.contains_key(group)
            {
                let new = self.new_sync_group_id();
                right_ids.insert(*group, new);
            }
        }
        if right_ids.is_empty() {
            return;
        }
        let mut leaving: HashMap<SyncGroupId, SyncGroupId> = HashMap::new();
        for (t, i, group) in crossing {
            if !right_ids.contains_key(&group) {
                continue;
            }
            let new = match leaving.get(&group) {
                Some(new) => *new,
                None => {
                    let new = self.new_sync_group_id();
                    leaving.insert(group, new);
                    new
                }
            };
            self.tracks[t].clips[i].sync_group = Some(new);
        }
        for clip in self.tracks.iter_mut().flat_map(|track| &mut track.clips) {
            if right_set.contains(&clip.id)
                && let Some(group) = clip.sync_group
            {
                clip.sync_group = right_ids.get(&group).copied().or(Some(group));
            }
        }
    }

    /// Keeps every sync group on one clock: in each group (timeline order of first
    /// members), the members on the clock most of them share keep the id (on a tie, the
    /// clock of the member that comes first: lowest track, then earliest start); the
    /// members on each other clock leave together under a new id; a member alone on its
    /// clock, and the last member of a group, lose their id. Ids are allocated in
    /// timeline order, so the result is deterministic; a group on one clock changes
    /// nothing and allocates nothing. Locked tracks count like the others: membership is
    /// no content of a track.
    pub(super) fn settle_sync_groups(&mut self) {
        let mut order: Vec<SyncGroupId> = Vec::new();
        let mut members: HashMap<SyncGroupId, Vec<(usize, usize, Clock)>> = HashMap::new();
        for (t, track) in self.tracks.iter().enumerate() {
            for (i, clip) in track.clips.iter().enumerate() {
                if let Some(group) = clip.sync_group {
                    let list = members.entry(group).or_default();
                    if list.is_empty() {
                        order.push(group);
                    }
                    list.push((t, i, clock(clip)));
                }
            }
        }
        let mut changes: Vec<(usize, usize, Option<SyncGroupId>)> = Vec::new();
        for group in order {
            // The members by clock, each part in timeline order of its first member.
            let mut parts: Vec<Vec<(usize, usize)>> = Vec::new();
            let mut part_of: HashMap<Clock, usize> = HashMap::new();
            for (t, i, clock) in &members[&group] {
                let p = *part_of.entry(*clock).or_insert_with(|| {
                    parts.push(Vec::new());
                    parts.len() - 1
                });
                parts[p].push((*t, *i));
            }
            let mut leader = 0;
            for (p, part) in parts.iter().enumerate() {
                if part.len() > parts[leader].len() {
                    leader = p;
                }
            }
            for (p, part) in parts.iter().enumerate() {
                let id = if part.len() < 2 {
                    None
                } else if p == leader {
                    continue;
                } else {
                    Some(self.new_sync_group_id())
                };
                changes.extend(part.iter().map(|(t, i)| (*t, *i, id)));
            }
        }
        for (t, i, id) in changes {
            self.tracks[t].clips[i].sync_group = id;
        }
    }

    /// [`Timeline::settle_sync_groups`] here and in every nested Group timeline: what a
    /// hand-edited file holds, or what repairing its clips when loading changed.
    pub(crate) fn repair_sync_groups(&mut self) {
        fn visit(timeline: &mut Timeline, depth: usize) {
            timeline.settle_sync_groups();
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

    /// The insertion rule: a clip `id` inserted with a recording's link and without a
    /// sync group (an edit link, or Unlink, opts out) joins the group of the first clip
    /// in timeline order on an unlocked track with that link on its clock that has one,
    /// or pairs with the first such clip in a new group. It never merges groups. This is
    /// how the parts the editor places one by one become one recording.
    pub(super) fn adopt_into_sync_group(&mut self, id: ClipId) {
        let Some(r) = self.find(id) else {
            return;
        };
        let clip = &self.tracks[r.track].clips[r.index];
        if clip.link.is_none()
            || clip.sync_group.is_some()
            || clip.edit_link.is_some()
            || clip.auto_sync_disabled
        {
            return;
        }
        let (link, at) = (clip.link, clock(clip));
        let mut first = None;
        let mut joined = None;
        'search: for (t, track) in self.tracks.iter().enumerate() {
            if track.locked {
                continue;
            }
            for (i, other) in track.clips.iter().enumerate() {
                if other.id == id
                    || other.link != link
                    || clock(other) != at
                    || other.edit_link.is_some()
                    || other.auto_sync_disabled
                {
                    continue;
                }
                first.get_or_insert((t, i));
                if other.sync_group.is_some() {
                    joined = other.sync_group;
                    break 'search;
                }
            }
        }
        let group = match (joined, first) {
            (Some(group), _) => group,
            (None, Some((t, i))) => {
                let group = self.new_sync_group_id();
                self.tracks[t].clips[i].sync_group = Some(group);
                group
            }
            (None, None) => return,
        };
        self.tracks[r.track].clips[r.index].sync_group = Some(group);
    }
}

#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod tests;
