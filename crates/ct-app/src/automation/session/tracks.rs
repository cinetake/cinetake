//! Stored focused-track metadata only. No clips, sources, validation or I/O.
use super::*;

impl Session {
    pub(super) fn inspect_tracks(
        &self,
        app: &EditorApp,
        offset: u64,
        limit: u32,
    ) -> TracksInspection {
        let tracks = &app.project().timeline.tracks;
        let count = tracks.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| tracks.get(start..))
            .unwrap_or(&[]);
        let page: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, track)| {
                let (name, name_truncated) = match &track.name {
                    Some(name) => {
                        let (name, cut) = bounded_text(name);
                        (Some(name), cut)
                    }
                    None => (None, false),
                };
                TrackInfo {
                    id: U64(track.id.0),
                    // The borrowed suffix starts at the raw focused Vec position.
                    track_index: U64(offset + index as u64),
                    name,
                    name_truncated,
                    locked: track.locked,
                    hidden: track.hidden,
                    muted: track.muted,
                    clip_count: U64(track.clips.len() as u64),
                    gain: Some(TrackGain::from_saved(track.volume)),
                    camera_exempt: Some(track.camera_exempt),
                    ducking: Some(track_ducking::inspect(track.ducking.as_ref())),
                    height: Some(track.height.map_or(TrackHeight::None, |height| {
                        TrackHeight::Value(U64(u64::from(height)))
                    })),
                    magnetic: Some(track.magnetic),
                }
            })
            .collect();
        let next_offset = offset
            .checked_add(page.len() as u64)
            .filter(|&next| next < count)
            .map(U64);
        TracksInspection {
            document: self.document_ref(app),
            track_count: U64(count),
            tracks: page,
            next_offset,
        }
    }
}

#[cfg(test)]
#[path = "tracks/tests.rs"]
mod tests;
