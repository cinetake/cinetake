//! Existing local annotation box and applicable corner radius; no path/key changes.
use super::super::protocol::{
    MAX_ANNOTATION_CORNER_RADIUS_MILLIPIXELS, MAX_ANNOTATION_SIZE_MILLIPIXELS,
    MIN_ANNOTATION_SIZE_MILLIPIXELS,
};
use ct_model::{
    Annotation, ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, ShapeKind},
};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Annotation> {
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation annotation identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let ClipSource::Annotation(annotation) = &mut row.clips[index].source else {
        return Err(EditError::UnsupportedGroup(
            "annotation geometry requires an existing annotation".into(),
        ));
    };
    Ok(annotation)
}
pub(super) fn set_size(
    timeline: &mut Timeline,
    id: ClipId,
    width_millipixels: u64,
    height_millipixels: u64,
) -> ct_model::EditResult<()> {
    let bounds = MIN_ANNOTATION_SIZE_MILLIPIXELS..=MAX_ANNOTATION_SIZE_MILLIPIXELS;
    if !bounds.contains(&width_millipixels) || !bounds.contains(&height_millipixels) {
        return Err(EditError::InvalidTime);
    }
    let saved = target(timeline, id)?;
    for (component, value) in saved
        .size
        .iter_mut()
        .zip([width_millipixels, height_millipixels])
    {
        let value = value as f32 / 1000.0;
        if *component != value {
            *component = value;
        }
    }
    Ok(())
}
pub(super) fn set_corner_radius(
    timeline: &mut Timeline,
    id: ClipId,
    radius_millipixels: u64,
) -> ct_model::EditResult<()> {
    if radius_millipixels > MAX_ANNOTATION_CORNER_RADIUS_MILLIPIXELS {
        return Err(EditError::InvalidTime);
    }
    let saved = target(timeline, id)?;
    if !matches!(
        saved.kind,
        AnnotationKind::Shape(ShapeKind::RoundedRectangle | ShapeKind::SpeechBubble)
    ) {
        return Err(EditError::UnsupportedGroup(
            "corner radius requires a RoundedRectangle or SpeechBubble annotation".into(),
        ));
    }
    let radius = radius_millipixels as f32 / 1000.0;
    if saved.style.corner_radius != radius {
        saved.style.corner_radius = radius;
    }
    Ok(())
}

#[cfg(test)]
#[path = "annotation_geometry/tests.rs"]
mod tests;
