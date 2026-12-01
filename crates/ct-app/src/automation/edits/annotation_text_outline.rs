//! Existing Shape+TextBlock outline only; explicit Set chooses a solid stroke.
use super::super::protocol::valid_annotation_text_outline_width;
use ct_model::{
    ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, Stroke, TextBlock},
};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut TextBlock> {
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
    if let ClipSource::Annotation(annotation) = &mut row.clips[index].source
        && matches!(annotation.kind, AnnotationKind::Shape(_))
    {
        return annotation.text.as_mut().ok_or_else(unsupported);
    }
    Err(unsupported())
}
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "text outline requires an existing Shape annotation with TextBlock".into(),
    )
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    color: [u8; 4],
    width_millipixels: u64,
) -> ct_model::EditResult<()> {
    if !valid_annotation_text_outline_width(width_millipixels) {
        return Err(EditError::InvalidTime);
    }
    let saved = target(timeline, id)?;
    let outline = Stroke {
        color,
        width: width_millipixels as f32 / 1000.0,
        dashed: false,
    };
    // This explicit whole-outline Set also replaces a legacy dashed outline;
    // no other text/shape style field is copied or normalized.
    if saved.outline != Some(outline) {
        saved.outline = Some(outline);
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.outline.take();
    Ok(())
}

#[cfg(test)]
#[path = "annotation_text_outline/tests.rs"]
mod tests;
