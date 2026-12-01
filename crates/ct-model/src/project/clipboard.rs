//! Media ownership for the editor clipboard, including nested clips and media mattes.
use super::*;
use crate::matte::MatteSource;
use crate::media_replacement::ReplacementStreams;
use crate::{Clip, ClipId, ClipSource, ClipboardContent, EditError, EditResult, Time};
use std::collections::{HashMap, HashSet};

/// A checked relink travels with Undo and can outlive media-bin cleanup.
/// This session metadata never changes project equality or the file format.
#[derive(Debug, Default, Clone)]
pub(crate) struct MediaReplacements(HashMap<MediaId, (PathBuf, std::sync::Arc<MediaItem>)>);

impl PartialEq for MediaReplacements {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl MediaReplacements {
    fn origin<'a>(&'a self, item: &'a MediaItem) -> &'a Path {
        match self.0.get(&item.id) {
            Some((origin, current)) if current.path == item.path => origin,
            _ => &item.path,
        }
    }

    pub(crate) fn record(&mut self, old: &MediaItem, current: &MediaItem) {
        let origin = self.origin(old).to_owned();
        self.0
            .insert(current.id, (origin, std::sync::Arc::new(current.clone())));
    }
}

impl Project {
    /// Keep an orphan transcript bound to its original source across bin cleanup
    /// and clipboard restoration. A different file must never inherit its ID.
    pub fn retain_media_items(&mut self, mut keep: impl FnMut(&MediaItem) -> bool) {
        let transcribed: HashSet<_> = self
            .transcripts
            .records()
            .iter()
            .map(|record| record.media)
            .collect();
        self.media.retain(|item| {
            if keep(item) {
                return true;
            }
            self.reserved_media_ids.reserve(item.id);
            if transcribed.contains(&item.id) {
                self.media_replacements.record(item, item);
            }
            false
        });
    }

    fn clipboard_source(&self, copied: &MediaItem, origin: &Path) -> MediaItem {
        let occupant = self.media(copied.id);
        // An item that says something else about where its content comes from is
        // not the source of the copied clips, whatever its id and its file.
        if let Some(owner) = occupant
            && (owner.path == copied.path || self.media_replacements.origin(owner) == origin)
            && (copied.provenance.is_none() || owner.provenance == copied.provenance)
        {
            return owner.clone();
        }
        // A cleanup can remove a confirmed replacement while the clipboard still
        // owns edits made against its predecessor. Undo selects its own snapshot.
        let source = self
            .media_replacements
            .0
            .get(&copied.id)
            .filter(|(first, _)| occupant.is_none() && first == origin)
            .map_or(copied, |(_, latest)| latest.as_ref());
        let reimport = self
            .media
            .iter()
            .filter(|item| item.path == source.path)
            .max_by_key(|item| {
                (
                    item.info == source.info,
                    item.provenance == source.provenance,
                    item.cursor == source.cursor,
                )
            });
        let mut wanted = reimport.unwrap_or(source).clone();
        wanted.cursor.clone_from(&source.cursor);
        // What the copied item says about where its content comes from goes with
        // the clips: a later import of the same file that says nothing must not
        // turn synthetic content into unknown.
        if wanted.provenance.is_none() {
            wanted.provenance.clone_from(&source.provenance);
        }
        wanted
    }
}

impl Clip {
    pub fn media_references(&self) -> impl Iterator<Item = MediaId> {
        let matte = self.effects.matte.and_then(|m| match m.source {
            MatteSource::Media(id) => Some(id),
            MatteSource::Track(_) => None,
        });
        self.source.media_id().into_iter().chain(matte)
    }

    pub fn remap_media_references(&mut self, ids: &HashMap<MediaId, MediaId>) {
        if let ClipSource::Media { media, .. } = &mut self.source
            && let Some(id) = ids.get(media)
        {
            *media = *id;
        }
        if let Some(matte) = &mut self.effects.matte
            && let MatteSource::Media(media) = &mut matte.source
            && let Some(id) = ids.get(media)
        {
            *media = *id;
        }
    }
}

impl ClipboardContent {
    fn clips_recursive(&self) -> Vec<&Clip> {
        let mut clips = Vec::new();
        for (_, clip) in &self.clips {
            clips.push(clip);
            if let ClipSource::Group(group) = &clip.source {
                clips.extend(group.timeline.clips_recursive());
            }
        }
        clips
    }

    pub fn retain_media(&mut self, project: &Project) -> EditResult<()> {
        for (_, clip) in &self.clips {
            if let Some(MatteSource::Track(id)) = clip.effects.matte.map(|matte| matte.source)
                && project
                    .timeline
                    .tracks
                    .iter()
                    .filter(|track| track.id == id)
                    .count()
                    != 1
            {
                return Err(EditError::ClipboardMatte);
            }
        }
        let used: HashSet<_> = self
            .clips_recursive()
            .into_iter()
            .flat_map(Clip::media_references)
            .collect();
        let media: Vec<_> = project
            .media
            .iter()
            .filter(|item| used.contains(&item.id))
            .cloned()
            .collect();
        let owners: HashSet<_> = media.iter().map(|item| item.id).collect();
        if owners != used || owners.len() != media.len() {
            return Err(EditError::ClipboardMedia);
        }
        self.media = media;
        self.media_origins = self
            .media
            .iter()
            .filter_map(|item| {
                let origin = project.media_replacements.origin(item);
                (origin != item.path).then(|| (item.id, origin.to_owned()))
            })
            .collect();
        Ok(())
    }

    /// Restore removed sources atomically with the pasted clips and captions, and
    /// remap an ID if an intervening history branch assigned it to a different file.
    pub fn paste_into(
        mut self,
        project: &mut Project,
        at: Time,
        track: usize,
    ) -> EditResult<Vec<ClipId>> {
        let clips = self.clips_recursive();
        let used: HashSet<_> = clips
            .iter()
            .flat_map(|clip| clip.media_references())
            .collect();
        let mut ids = HashMap::new();
        let mut streams = HashMap::new();
        let transcribed: HashSet<_> = project
            .transcripts
            .records()
            .iter()
            .map(|record| record.media)
            .collect();
        let occupied = project.media_id_reservations();
        let mut reservations = occupied.clone();
        let mut last_id = project.next_media_id;
        let mut restored = Vec::new();
        let captured: HashSet<_> = self.media.iter().map(|item| item.id).collect();
        if captured != used || captured.len() != self.media.len() {
            return Err(EditError::ClipboardMedia);
        }
        for &id in &used {
            reservations.reserve(id);
        }
        for copied in &self.media {
            let origin = self.media_origins.get(&copied.id).unwrap_or(&copied.path);
            let mut wanted = project.clipboard_source(copied, origin);
            if wanted.info != copied.info {
                let mapping =
                    ReplacementStreams::checked(copied.id, &copied.info, &mut wanted.info, &clips)?;
                streams.insert(copied.id, mapping);
            }
            // A matte may need a different primary video than another user of
            // this file. Reuse an equivalent entry or stage a separate binding.
            let equivalent = |item: &MediaItem| {
                item.path == wanted.path
                    && item.info == wanted.info
                    && item.cursor == wanted.cursor
                    && item.provenance == wanted.provenance
            };
            let restores_transcript = transcribed.contains(&copied.id)
                && project.media(copied.id).is_none()
                && project
                    .media_replacements
                    .0
                    .get(&copied.id)
                    .is_some_and(|(first, _)| first == origin);
            let existing = project
                .media(wanted.id)
                .filter(|item| equivalent(item))
                .or_else(|| {
                    project
                        .media
                        .iter()
                        .chain(&restored)
                        .find(|item| equivalent(item))
                });
            let target = if let Some(item) = existing.filter(|_| !restores_transcript) {
                item.id
            } else {
                wanted.id = if restores_transcript || !occupied.contains(copied.id) {
                    copied.id
                } else {
                    super::media_ids::allocate(&mut last_id, &mut reservations)
                };
                let id = wanted.id;
                restored.push(wanted);
                id
            };
            ids.insert(copied.id, target);
        }
        if !ids.is_empty() {
            let update = |clip: &mut Clip| {
                if let Some(mapping) = clip.source.media_id().and_then(|id| streams.get(&id)) {
                    mapping.apply(clip);
                }
                clip.remap_media_references(&ids);
            };
            for (_, clip) in &mut self.clips {
                update(clip);
                if let ClipSource::Group(group) = &mut clip.source {
                    group.timeline.for_each_clip_mut(update);
                }
            }
        }
        let created = project.timeline.paste(&self, at, track)?;
        project.media.extend(restored);
        project.next_media_id = last_id;
        project.reserve_media_ids(&reservations);
        Ok(created)
    }
}
