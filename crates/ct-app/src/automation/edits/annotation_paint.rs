//! Existing annotation fill/stroke slots only, with distinct Shape/Line admission.
use super::super::protocol::{
    CaptionBackground, MAX_ANNOTATION_STROKE_WIDTH_MILLIPIXELS,
    MIN_ANNOTATION_STROKE_WIDTH_MILLIPIXELS,
};
use ct_model::{
    Annotation, ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, Stroke},
};

fn target(
    timeline: &mut Timeline,
    id: ClipId,
    allow_line: bool,
) -> ct_model::EditResult<&mut Annotation> {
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
    if !matches!(annotation.kind, AnnotationKind::Shape(_))
        && !(allow_line && matches!(annotation.kind, AnnotationKind::Line { .. }))
    {
        return Err(unsupported());
    }
    Ok(annotation)
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "annotation paint requires a Shape, or a Line for stroke operations".into(),
    )
}

pub(super) fn set_fill(
    timeline: &mut Timeline,
    id: ClipId,
    fill: CaptionBackground,
) -> ct_model::EditResult<()> {
    let annotation = target(timeline, id, false)?;
    let fill = match fill {
        CaptionBackground::None => None,
        CaptionBackground::Rgba(color) => Some(color),
    };
    if annotation.style.fill != fill {
        annotation.style.fill = fill;
    }
    Ok(())
}
pub(super) fn set_stroke(
    timeline: &mut Timeline,
    id: ClipId,
    color: [u8; 4],
    width_millipixels: u64,
    dashed: bool,
) -> ct_model::EditResult<()> {
    if !(MIN_ANNOTATION_STROKE_WIDTH_MILLIPIXELS..=MAX_ANNOTATION_STROKE_WIDTH_MILLIPIXELS)
        .contains(&width_millipixels)
    {
        return Err(EditError::InvalidTime);
    }
    let annotation = target(timeline, id, true)?;
    let width = width_millipixels as f32 / 1000.0;
    if let Some(saved) = annotation.style.stroke.as_mut() {
        if saved.color != color {
            saved.color = color;
        }
        if saved.width != width {
            saved.width = width;
        }
        if saved.dashed != dashed {
            saved.dashed = dashed;
        }
    } else {
        annotation.style.stroke = Some(Stroke {
            color,
            width,
            dashed,
        });
    }
    Ok(())
}
pub(super) fn clear_stroke(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Clear recovery retains the source/identity/lock guard but accepts bad old widths.
    let _ = target(timeline, id, true)?.style.stroke.take();
    Ok(())
}

#[cfg(test)]
#[path = "annotation_paint/tests.rs"]
mod tests;
