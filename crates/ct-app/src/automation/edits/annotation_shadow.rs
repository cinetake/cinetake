//! Existing Shape/Line shadow slot with the Properties distance-to-offset formula.
use super::super::protocol::valid_annotation_shadow;
use ct_model::{
    Annotation, ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, Shadow},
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
        return Err(unsupported());
    };
    if !matches!(
        annotation.kind,
        AnnotationKind::Shape(_) | AnnotationKind::Line { .. }
    ) {
        return Err(unsupported());
    }
    Ok(annotation)
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "annotation shadow requires an existing Shape or Line annotation".into(),
    )
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    color: [u8; 4],
    distance_millipixels: i64,
    blur_millipixels: u64,
) -> ct_model::EditResult<()> {
    if !valid_annotation_shadow(distance_millipixels, blur_millipixels) {
        return Err(EditError::InvalidTime);
    }
    let annotation = target(timeline, id)?;
    let y = distance_millipixels as f32 / 1000.0;
    let offset = [y * 0.66, y];
    let blur = blur_millipixels as f32 / 1000.0;
    if let Some(saved) = annotation.style.shadow.as_mut() {
        if saved.color != color {
            saved.color = color;
        }
        for (component, value) in saved.offset.iter_mut().zip(offset) {
            if *component != value {
                *component = value;
            }
        }
        if saved.blur != blur {
            saved.blur = blur;
        }
    } else {
        annotation.style.shadow = Some(Shadow {
            color,
            offset,
            blur,
        });
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Removal retains admission but never validates malformed legacy shadow floats.
    let _ = target(timeline, id)?.style.shadow.take();
    Ok(())
}

#[cfg(test)]
#[path = "annotation_shadow/tests.rs"]
mod tests;
