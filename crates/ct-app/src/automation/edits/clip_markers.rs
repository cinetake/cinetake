//! Explicit clip-local source-clock points; no allocator or clock reinterpretation.
use super::super::protocol::MAX_TEXT_BYTES;
use ct_model::{Clip, ClipId, ClipMarker, EditError, MarkerId, Time, Timeline};
use std::collections::HashSet;

fn ambiguous() -> EditError {
    EditError::UnsupportedGroup("automation clip or local marker identity is ambiguous".into())
}
fn target(
    timeline: &mut Timeline,
    clip: ClipId,
    marker: MarkerId,
) -> ct_model::EditResult<&mut Clip> {
    if clip.0 == 0 || marker.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, item)| (item.id == clip).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(ambiguous());
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let saved = &mut row.clips[index];
    let mut seen = HashSet::new();
    if saved.markers.iter().any(|point| !seen.insert(point.id)) {
        return Err(ambiguous());
    }
    Ok(saved)
}
fn point(clip: &Clip, source_time: Time, label: &str) -> ct_model::EditResult<()> {
    if source_time < Time::ZERO
        || clip
            .source_len
            .is_some_and(|end| end <= Time::ZERO || source_time >= end)
        || label.len() > MAX_TEXT_BYTES
        || label.contains('\0')
    {
        return Err(EditError::InvalidTime);
    }
    Ok(())
}
pub(super) fn add(
    timeline: &mut Timeline,
    clip: ClipId,
    marker: MarkerId,
    source_time: Time,
    label: &str,
) -> ct_model::EditResult<()> {
    let saved = target(timeline, clip, marker)?;
    point(saved, source_time, label)?;
    if saved.markers.iter().any(|point| point.id == marker) {
        return Err(ambiguous());
    }
    saved.markers.push(ClipMarker {
        id: marker,
        source_time,
        label: label.to_owned(),
    });
    saved
        .markers
        .sort_by_key(|point| (point.source_time, point.id));
    Ok(())
}
pub(super) fn update(
    timeline: &mut Timeline,
    clip: ClipId,
    marker: MarkerId,
    source_time: Time,
    label: &str,
) -> ct_model::EditResult<()> {
    let saved = target(timeline, clip, marker)?;
    point(saved, source_time, label)?;
    let old = saved
        .markers
        .iter()
        .find(|point| point.id == marker)
        .ok_or(EditError::NotFound)?;
    // Equality does not incidentally sort older metadata or create history.
    if old.source_time == source_time && old.label == label {
        return Ok(());
    }
    timeline.set_clip_marker(clip, marker, source_time, label)
}
pub(super) fn remove(
    timeline: &mut Timeline,
    clip: ClipId,
    marker: MarkerId,
) -> ct_model::EditResult<()> {
    let saved = target(timeline, clip, marker)?;
    if !saved.markers.iter().any(|point| point.id == marker) {
        return Err(EditError::NotFound);
    }
    // No source-length/time/label validation: explicit removal can clean bad metadata.
    timeline.remove_clip_marker(clip, marker)
}

#[cfg(test)]
#[path = "clip_markers/tests.rs"]
mod tests;
