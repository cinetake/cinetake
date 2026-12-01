//! Clip-attached chapter points and a shared resolver for local and nested clocks.

use super::*;

/// A point on a clip's source clock. Trimming hides points without removing them.
/// IDs are local to the containing clip, so split copies can retain their metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipMarker {
    pub id: MarkerId,
    pub source_time: Time,
    #[serde(default)]
    pub label: String,
}

/// Stable address relative to the timeline whose markers were resolved.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MarkerAddress {
    pub path: Vec<ClipId>,
    pub clip: Option<ClipId>,
    pub id: MarkerId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMarker {
    pub time: Time,
    pub label: String,
    pub address: MarkerAddress,
}

/// Canonical marker metadata without copying labels that may never be displayed.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMarkerRef<'a> {
    pub time: Time,
    pub label: &'a str,
    pub address: MarkerAddress,
}

impl ResolvedMarkerRef<'_> {
    pub fn into_owned(self) -> ResolvedMarker {
        ResolvedMarker {
            time: self.time,
            label: self.label.to_owned(),
            address: self.address,
        }
    }
}

impl Clip {
    /// First visible occurrence of a source point, with half-open clip boundaries.
    /// A matching frozen sample occurs once at the start of its still instance.
    pub fn marker_time(&self, source: Time) -> Option<Time> {
        if self.is_still() {
            return (source == self.source_in).then_some(self.start);
        }
        if source < self.source_in || source >= self.source_out() {
            return None;
        }
        self.timeline_time(source)
            .filter(|time| self.contains(*time))
    }

    pub(super) fn validate_markers(&self) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for marker in &self.markers {
            if (self.source_len.is_some() && marker.source_time < Time::ZERO)
                || !ids.insert(marker.id)
            {
                return Err(format!("clip {:?} has invalid marker data", self.id));
            }
        }
        Ok(())
    }
}

impl Timeline {
    pub fn has_clip_markers(&self) -> bool {
        self.clips_recursive()
            .iter()
            .any(|clip| !clip.markers.is_empty())
    }

    /// Metadata remains present on hidden/muted tracks, like timeline markers.
    pub fn resolved_markers(&self) -> Vec<ResolvedMarker> {
        self.resolved_marker_refs()
            .into_iter()
            .map(ResolvedMarkerRef::into_owned)
            .collect()
    }

    /// Resolve each containing clip's clock before sorting by time and full address.
    /// Labels borrow their original owner; only address/time metadata is allocated.
    pub fn resolved_marker_refs(&self) -> Vec<ResolvedMarkerRef<'_>> {
        let mut out: Vec<_> = self
            .markers
            .iter()
            .map(|marker| ResolvedMarkerRef {
                time: marker.time,
                label: &marker.label,
                address: MarkerAddress {
                    path: Vec::new(),
                    clip: None,
                    id: marker.id,
                },
            })
            .collect();
        for clip in self.tracks.iter().flat_map(|track| &track.clips) {
            for marker in &clip.markers {
                if let Some(time) = clip.marker_time(marker.source_time) {
                    out.push(ResolvedMarkerRef {
                        time,
                        label: &marker.label,
                        address: MarkerAddress {
                            path: Vec::new(),
                            clip: Some(clip.id),
                            id: marker.id,
                        },
                    });
                }
            }
            if let ClipSource::Group(group) = &clip.source {
                for mut marker in group.timeline.resolved_marker_refs() {
                    if let Some(time) = clip.marker_time(marker.time) {
                        marker.time = time;
                        marker.address.path.insert(0, clip.id);
                        out.push(marker);
                    }
                }
            }
        }
        out.sort_by(|a, b| (a.time, &a.address).cmp(&(b.time, &b.address)));
        out
    }

    /// Places a marker on the source frame shown at `time` in this timeline.
    pub fn add_clip_marker(
        &mut self,
        clip: ClipId,
        time: Time,
        label: impl Into<String>,
    ) -> EditResult<MarkerId> {
        let r = self.marker_clip_ref(clip)?;
        let clip = &mut self.tracks[r.track].clips[r.index];
        if !clip.contains(time) {
            return Err(EditError::InvalidTime);
        }
        let id = ids::clip_marker_id(&clip.markers);
        clip.markers.push(ClipMarker {
            id,
            source_time: clip.source_time(time),
            label: label.into(),
        });
        clip.markers
            .sort_by_key(|marker| (marker.source_time, marker.id));
        Ok(id)
    }

    pub fn set_clip_marker(
        &mut self,
        clip: ClipId,
        id: MarkerId,
        source_time: Time,
        label: impl Into<String>,
    ) -> EditResult<()> {
        let r = self.marker_clip_ref(clip)?;
        let clip = &mut self.tracks[r.track].clips[r.index];
        if clip
            .source_len
            .is_some_and(|end| source_time < Time::ZERO || source_time >= end)
        {
            return Err(EditError::InvalidTime);
        }
        let marker = clip
            .markers
            .iter_mut()
            .find(|marker| marker.id == id)
            .ok_or(EditError::NotFound)?;
        marker.source_time = source_time;
        marker.label = label.into();
        clip.markers
            .sort_by_key(|marker| (marker.source_time, marker.id));
        Ok(())
    }

    pub fn remove_clip_marker(&mut self, clip: ClipId, id: MarkerId) -> EditResult<()> {
        let r = self.marker_clip_ref(clip)?;
        let markers = &mut self.tracks[r.track].clips[r.index].markers;
        let index = markers
            .iter()
            .position(|marker| marker.id == id)
            .ok_or(EditError::NotFound)?;
        markers.remove(index);
        Ok(())
    }

    fn marker_clip_ref(&self, clip: ClipId) -> EditResult<ClipRef> {
        let r = self.find(clip).ok_or(EditError::NotFound)?;
        if self.tracks[r.track].locked {
            return Err(EditError::Locked);
        }
        Ok(r)
    }

    pub fn rename_marker(&mut self, id: MarkerId, label: impl Into<String>) -> EditResult<()> {
        self.markers
            .iter_mut()
            .find(|marker| marker.id == id)
            .ok_or(EditError::NotFound)?
            .label = label.into();
        Ok(())
    }
}

#[cfg(test)]
mod clock_tests;
#[cfg(test)]
mod tests;
