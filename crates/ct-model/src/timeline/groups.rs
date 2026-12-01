//! Nested timeline editing. Transactions reject flattening that changes composition.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::captions::CaptionId;
use crate::matte::MatteSource;

/// Bounded nesting keeps hand-edited projects and recursive renderers predictable.
pub const MAX_GROUP_DEPTH: usize = 16;

/// A transparent composition on the root project's canvas and media table.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Group {
    pub timeline: Timeline,
    /// Library compositions can retain their original canvas; ordinary groups
    /// inherit the nearest ancestor's canvas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<[u32; 2]>,
}

impl Group {
    pub fn new(timeline: Timeline) -> Self {
        Self {
            timeline,
            canvas: None,
        }
    }
}

fn unsupported(reason: &str) -> EditError {
    EditError::UnsupportedGroup(reason.into())
}

impl Timeline {
    /// Checks only the depth bound, including before serializing an in-memory tree.
    pub fn validate_group_nesting(&self) -> Result<(), String> {
        fn visit(timeline: &Timeline, depth: usize) -> Result<(), String> {
            if depth > MAX_GROUP_DEPTH {
                return Err(format!("group nesting exceeds {MAX_GROUP_DEPTH} levels"));
            }
            for clip in timeline.tracks.iter().flat_map(|t| &t.clips) {
                if let ClipSource::Group(group) = &clip.source {
                    visit(&group.timeline, depth + 1)?;
                }
            }
            Ok(())
        }
        visit(self, 0)
    }
    pub fn canvas_at_path(&self, path: &[ClipId], inherited: [u32; 2]) -> Option<[u32; 2]> {
        if path.len() > MAX_GROUP_DEPTH {
            return None;
        }
        let mut canvas = inherited;
        let mut timeline = self;
        for id in path {
            let ClipSource::Group(group) = &timeline.clip(*id)?.source else {
                return None;
            };
            canvas = group.canvas.unwrap_or(canvas);
            timeline = &group.timeline;
        }
        Some(canvas)
    }
    /// Resolves a breadcrumb of group clip identifiers, starting at this timeline.
    pub fn at_path(&self, path: &[ClipId]) -> Option<&Self> {
        if path.len() > MAX_GROUP_DEPTH {
            return None;
        }
        let mut timeline = self;
        for id in path {
            let ClipSource::Group(group) = &timeline.clip(*id)?.source else {
                return None;
            };
            timeline = &group.timeline;
        }
        Some(timeline)
    }

    pub fn at_path_mut(&mut self, path: &[ClipId]) -> Option<&mut Self> {
        if path.len() > MAX_GROUP_DEPTH {
            return None;
        }
        let mut timeline = self;
        for id in path {
            let ClipSource::Group(group) = &mut timeline.clip_mut(*id)?.source else {
                return None;
            };
            timeline = &mut group.timeline;
        }
        Some(timeline)
    }

    /// Depth-first traversal including group wrappers. IDs are local to a timeline.
    pub fn clips_recursive(&self) -> Vec<&Clip> {
        fn visit<'a>(timeline: &'a Timeline, depth: usize, out: &mut Vec<&'a Clip>) {
            for clip in timeline.tracks.iter().flat_map(|t| &t.clips) {
                out.push(clip);
                if depth < MAX_GROUP_DEPTH
                    && let ClipSource::Group(group) = &clip.source
                {
                    visit(&group.timeline, depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        visit(self, 0, &mut out);
        out
    }

    pub fn for_each_clip_mut(&mut self, mut f: impl FnMut(&mut Clip)) {
        fn visit(timeline: &mut Timeline, depth: usize, f: &mut impl FnMut(&mut Clip)) {
            for clip in timeline.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                f(clip);
                if depth < MAX_GROUP_DEPTH
                    && let ClipSource::Group(group) = &mut clip.source
                {
                    visit(&mut group.timeline, depth + 1, f);
                }
            }
        }
        visit(self, 0, &mut f);
    }

    /// Gives copied instances their own IDs, preserving links, sync groups and
    /// internal matte edges. Caption IDs remain local to their caption lane.
    pub fn remap_ids(&mut self) {
        let mut allocator = ids::Allocator::new(self.max_recursive_id(), self.issued_ids.clone());
        allocator.include(self, true);
        self.remap_with(&mut allocator);
    }

    fn max_recursive_id(&self) -> u64 {
        let mut largest = self.next_id.max(self.issued_ids.maximum());
        for track in &self.tracks {
            largest = largest.max(track.id.0);
            for clip in &track.clips {
                largest = largest.max(clip.id.0).max(clip.link.map_or(0, |l| l.0));
                largest = largest.max(clip.sync_group.map_or(0, |g| g.0));
                largest = largest.max(clip.edit_link.map_or(0, |l| l.0));
                if let Some(MatteSource::Track(id)) = clip.effects.matte.map(|m| m.source) {
                    largest = largest.max(id.0);
                }
                if let ClipSource::Group(group) = &clip.source {
                    largest = largest.max(group.timeline.max_recursive_id());
                }
            }
        }
        for marker in &self.markers {
            largest = largest.max(marker.id.0);
        }
        // Caption IDs have their own lane-local namespace. Imported values must
        // not move the structural counter, including in recursively copied groups.
        // Remapping still reserves one structural-counter value per output cue.
        largest
    }

    /// A scalar caller supplies monotone authority only: it cannot describe
    /// occupied or pending low IDs after overflow. Refuse exhaustion atomically.
    pub fn remap_ids_from(&mut self, counter: &mut u64) -> EditResult<()> {
        let start = (*counter).max(self.max_recursive_id());
        let end = self
            .remap_count()
            .and_then(|count| start.checked_add(count))
            .ok_or_else(|| unsupported("identifier counter exhausted"))?;
        let mut allocator = ids::Allocator::new(start, ids::Reservations::default());
        self.remap_with(&mut allocator);
        debug_assert_eq!(allocator.cursor, end);
        *counter = end;
        Ok(())
    }

    fn remap_count(&self) -> Option<u64> {
        let mut count = (self.tracks.len() as u64)
            .checked_add(self.markers.len() as u64)?
            .checked_add(self.captions.cues.len() as u64)?;
        let mut links = HashSet::new();
        let mut sync = HashSet::new();
        let mut edit = HashSet::new();
        for clip in self.tracks.iter().flat_map(|track| &track.clips) {
            count = count.checked_add(1)?;
            links.extend(clip.link);
            sync.extend(clip.sync_group);
            edit.extend(clip.edit_link);
            if let ClipSource::Group(group) = &clip.source {
                count = count.checked_add(group.timeline.remap_count()?)?;
            }
        }
        count
            .checked_add(links.len() as u64)?
            .checked_add(sync.len() as u64)?
            .checked_add(edit.len() as u64)
    }

    /// Actual Paste/Ungroup owns the destination's occupied AND pending IDs.
    /// One context reserves every output, including nested and not-yet-inserted
    /// objects. Neither the source instance nor a scalar can supply this authority.
    pub(super) fn remap_instance(&mut self, child: &mut Timeline) {
        self.ensure_next_id();
        let start = self.max_recursive_id().max(child.max_recursive_id());
        let mut allocator = ids::Allocator::new(start, self.issued_ids.clone());
        allocator.include(self, true);
        allocator.include(child, true);
        child.remap_with(&mut allocator);
        self.next_id = allocator.cursor;
        self.issued_ids = allocator.issued;
    }

    fn remap_with(&mut self, allocator: &mut ids::Allocator) {
        let mut local = self.issued_ids.clone();
        let mut tracks = HashMap::new();
        for track in &mut self.tracks {
            let old = track.id;
            track.id = TrackId(allocator.local(&mut local));
            tracks
                .entry(old)
                .and_modify(|owner| *owner = None)
                .or_insert(Some(track.id));
        }
        let mut links = HashMap::new();
        let mut sync_groups = HashMap::new();
        let mut edit_links = HashMap::new();
        for track in &mut self.tracks {
            for clip in &mut track.clips {
                clip.remap_audio_source(|id| tracks.get(&id).copied().flatten());
                clip.id = ClipId(allocator.local(&mut local));
                if let Some(link) = clip.link {
                    clip.link = Some(
                        *links
                            .entry(link)
                            .or_insert_with(|| LinkId(allocator.local(&mut local))),
                    );
                }
                if let Some(group) = clip.sync_group {
                    clip.sync_group = Some(
                        *sync_groups
                            .entry(group)
                            .or_insert_with(|| SyncGroupId(allocator.local(&mut local))),
                    );
                }
                if let Some(link) = clip.edit_link {
                    clip.edit_link = Some(
                        *edit_links
                            .entry(link)
                            .or_insert_with(|| EditLinkId(allocator.local(&mut local))),
                    );
                }
                if let Some(matte) = &mut clip.effects.matte
                    && let MatteSource::Track(id) = &mut matte.source
                    && let Some(Some(new)) = tracks.get(id)
                {
                    *id = *new;
                }
                if let ClipSource::Group(group) = &mut clip.source {
                    group.timeline.remap_with(allocator);
                }
            }
        }
        for marker in &mut self.markers {
            marker.id = MarkerId(allocator.local(&mut local));
        }
        for cue in &mut self.captions.cues {
            cue.id = CaptionId(allocator.local(&mut local));
        }
        self.next_id = allocator.cursor;
        self.issued_ids = local;
    }

    /// Refreshes edited child source lengths. An untouched full-length wrapper follows
    /// its children when room permits; trimmed instances retain their chosen window.
    pub fn refresh_group_lengths(&mut self) {
        for track in &mut self.tracks {
            for i in 0..track.clips.len() {
                let next = track.clips.get(i + 1).map(|c| c.start);
                let clip = &mut track.clips[i];
                let ClipSource::Group(group) = &mut clip.source else {
                    continue;
                };
                group.timeline.refresh_group_lengths();
                let end = group.timeline.end().max(MIN_CLIP_DURATION);
                let full = clip.source_in == Time::ZERO
                    && clip.speed.is_normal()
                    && clip.source_len == Some(clip.duration);
                if full && next.is_none_or(|next| clip.start + end <= next) && !track.magnetic {
                    clip.duration = end;
                }
                let previous = if full {
                    Time::ZERO
                } else {
                    clip.source_len.unwrap_or(Time::ZERO)
                };
                clip.source_len = Some(previous.max(end).max(clip.source_out()));
            }
        }
    }
}

mod camera;
mod edit;
mod extract;
pub use extract::CompositionExtract;
