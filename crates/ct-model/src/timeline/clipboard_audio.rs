//! Track references of clips crossing a clipboard boundary.

use std::collections::{HashMap, HashSet};

use super::{Clip, ClipId, ClipboardContent, EditError, EditResult, Timeline, TrackId};
use crate::matte::MatteSource;

impl Timeline {
    pub(super) fn copied_audio_tracks(
        &self,
        clips: &[(usize, Clip)],
        lowest: usize,
    ) -> Vec<(usize, TrackId)> {
        let mut seen = HashSet::new();
        clips
            .iter()
            .filter(|(offset, _)| seen.insert(*offset))
            .map(|(offset, _)| (*offset, self.tracks[lowest + offset].id))
            .collect()
    }

    /// Resolve direct clip references after every destination is known.
    /// Nested groups have their own namespace and use whole-timeline ID remapping.
    pub(super) fn remap_pasted_track_sources(
        &mut self,
        content: &ClipboardContent,
        created: &[ClipId],
    ) -> EditResult<()> {
        let offsets: HashSet<_> = content.clips.iter().map(|(offset, _)| *offset).collect();
        let origins: HashMap<_, _> = content.source_tracks.iter().copied().collect();
        let origin_ids: HashSet<_> = content.source_tracks.iter().map(|(_, id)| *id).collect();
        // The public clipboard may have old or manually constructed metadata. Never
        // infer ownership from a numeric coincidence in the receiving timeline.
        let proven = origins.len() == offsets.len()
            && origins.len() == content.source_tracks.len()
            && origin_ids.len() == origins.len()
            && offsets.iter().all(|offset| origins.contains_key(offset));
        let mut destinations: HashMap<TrackId, Option<TrackId>> = HashMap::new();
        if proven {
            for ((offset, _), id) in content.clips.iter().zip(created) {
                let origin = origins[offset];
                let destination = self.find(*id).map(|place| self.tracks[place.track].id);
                destinations
                    .entry(origin)
                    .and_modify(|prior| {
                        if *prior != destination {
                            *prior = None;
                        }
                    })
                    .or_insert(destination);
            }
        }
        let mut local_counts = HashMap::new();
        for track in &self.tracks {
            *local_counts.entry(track.id).or_insert(0_usize) += 1;
        }
        let resolve = |source| {
            if !proven {
                return None;
            }
            let destination = if origin_ids.contains(&source) {
                destinations.get(&source).copied().flatten()
            } else {
                content.preserve_external_audio_sources.then_some(source)
            };
            destination.filter(|id| local_counts.get(id) == Some(&1))
        };
        for id in created {
            if let Some(place) = self.find(*id) {
                let clip = &mut self.tracks[place.track].clips[place.index];
                clip.remap_audio_source(resolve);
                if let Some(matte) = &mut clip.effects.matte
                    && let MatteSource::Track(source) = &mut matte.source
                {
                    if !proven {
                        return Err(EditError::ClipboardMatte);
                    }
                    if origin_ids.contains(source) {
                        // One mask cannot sample copies spread over multiple rows.
                        *source = resolve(*source).ok_or(EditError::Overlap)?;
                    } else if !(content.preserve_external_matte_sources
                        || content.preserve_external_audio_sources)
                        || local_counts.get(source) != Some(&1)
                    {
                        return Err(EditError::ClipboardMatte);
                    }
                }
            }
        }
        Ok(())
    }

    /// A selected subset becomes a new composition. References to tracks outside
    /// that subset are explicitly unbound, while present local identities survive.
    pub(super) fn retain_local_audio_sources(&mut self) {
        let mut counts = HashMap::new();
        for track in &self.tracks {
            *counts.entry(track.id).or_insert(0_usize) += 1;
        }
        for clip in self.tracks.iter_mut().flat_map(|track| &mut track.clips) {
            clip.remap_audio_source(|id| (counts.get(&id) == Some(&1)).then_some(id));
        }
    }
}
