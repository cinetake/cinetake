//! Raw bounded rows from one unique clip in the already-admitted current focus.
use super::*;

impl Session {
    pub(super) fn inspect_clip_markers(
        &self,
        app: &EditorApp,
        clip: U64,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "marker page limit must be 1..64",
            ));
        }
        let mut matching = app
            .project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|item| item.id.0 == clip.0);
        let saved = matching
            .next()
            .ok_or_else(|| Failure::new(Code::NotFound, "clip is absent from the current focus"))?;
        if matching.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "focused clip identity is ambiguous",
            ));
        }
        let count = saved.markers.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| saved.markers.get(start..))
            .unwrap_or(&[]);
        let markers: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .map(|point| {
                let (label, label_truncated) = bounded_text(&point.label);
                ClipMarkerInfo {
                    id: U64(point.id.0),
                    source_time: I64(point.source_time.ticks()),
                    label,
                    label_truncated,
                }
            })
            .collect();
        let next_offset = offset
            .checked_add(markers.len() as u64)
            .filter(|next| *next < count)
            .map(U64);
        Ok(Outcome::ClipMarkersInfo {
            document: self.document_ref(app),
            clip,
            marker_count: U64(count),
            markers,
            next_offset,
        })
    }
}

#[cfg(test)]
#[path = "clip_markers/tests.rs"]
mod tests;
