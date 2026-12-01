use super::*;
use crate::media::MediaIdReservations;

impl Project {
    /// Metadata-only allocation authority, including unresolved references that
    /// ordinary loading deliberately preserves for recovery.
    pub fn media_id_reservations(&self) -> MediaIdReservations {
        let mut ids = self.reserved_media_ids.clone();
        ids.reserve(MediaId(self.next_media_id));
        for item in &self.media {
            ids.reserve(item.id);
        }
        for record in self.transcripts.records() {
            ids.reserve(record.media);
        }
        include_timeline(&mut ids, &self.timeline);
        ids
    }

    /// Transfer exclusions from a runtime importer or a complete root view.
    /// This does not create saved content, an Undo entry or a new ID by itself.
    pub fn reserve_media_ids(&mut self, ids: &MediaIdReservations) {
        self.reserved_media_ids.extend(ids);
    }

    pub fn new_media_id(&mut self) -> MediaId {
        let mut ids = self.media_id_reservations();
        let id = allocate(&mut self.next_media_id, &mut ids);
        self.reserved_media_ids = ids;
        id
    }
}

pub(super) fn allocate(last: &mut u64, ids: &mut MediaIdReservations) -> MediaId {
    let cursor = if *last == 0 { ids.maximum() } else { *last };
    let id = ids.allocate_from(cursor.checked_add(1).unwrap_or(1));
    *last = id.0;
    id
}

fn include_timeline(ids: &mut MediaIdReservations, timeline: &Timeline) {
    for track in &timeline.tracks {
        for clip in &track.clips {
            if let Some(id) = clip.source.media_id() {
                ids.reserve(id);
            }
            if let Some(crate::matte::Matte {
                source: crate::matte::MatteSource::Media(id),
                ..
            }) = clip.effects.matte
            {
                ids.reserve(id);
            }
            if let crate::ClipSource::Group(group) = &clip.source {
                include_timeline(ids, &group.timeline);
            }
        }
    }
}
