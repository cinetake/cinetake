//! Existing Shape+TextBlock appearance only; no text replacement or font lookup.
use super::super::protocol::{
    AnnotationVAlign, CaptionAlignment, MAX_ANNOTATION_TEXT_SIZE_MILLIPIXELS,
    MIN_ANNOTATION_TEXT_SIZE_MILLIPIXELS, valid_caption_font,
};
use ct_model::{
    ClipId, ClipSource, EditError, Timeline,
    annotation::{AnnotationKind, TextBlock, VAlign},
};

pub(super) struct Parameters<'a> {
    pub font: &'a str,
    pub size_millipixels: u64,
    pub color: [u8; 4],
    pub bold: bool,
    pub italic: bool,
    pub align: CaptionAlignment,
    pub valign: AnnotationVAlign,
}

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
            "automation clip identity is ambiguous".into(),
        ));
    }
    let track = &mut timeline.tracks[track];
    if track.locked {
        return Err(EditError::Locked);
    }
    if let ClipSource::Annotation(annotation) = &mut track.clips[index].source
        && matches!(annotation.kind, AnnotationKind::Shape(_))
    {
        return annotation.text.as_mut().ok_or_else(|| {
            EditError::UnsupportedGroup(
                "annotation text style requires an existing TextBlock".into(),
            )
        });
    }
    Err(EditError::UnsupportedGroup(
        "annotation text style requires a Shape annotation with text".into(),
    ))
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    value: Parameters<'_>,
) -> ct_model::EditResult<()> {
    if !valid_caption_font(value.font)
        || !(MIN_ANNOTATION_TEXT_SIZE_MILLIPIXELS..=MAX_ANNOTATION_TEXT_SIZE_MILLIPIXELS)
            .contains(&value.size_millipixels)
    {
        return Err(EditError::InvalidTime);
    }
    let saved = target(timeline, id)?;
    let size = value.size_millipixels as f32 / 1_000.0;
    let align = value.align.into();
    let valign = match value.valign {
        AnnotationVAlign::Top => VAlign::Top,
        AnnotationVAlign::Middle => VAlign::Middle,
        AnnotationVAlign::Bottom => VAlign::Bottom,
    };
    // Compare each field: do not replace the block or normalize any retained field.
    if saved.font != value.font {
        saved.font = value.font.to_owned();
    }
    if saved.size != size {
        saved.size = size;
    }
    if saved.color != value.color {
        saved.color = value.color;
    }
    if saved.bold != value.bold {
        saved.bold = value.bold;
    }
    if saved.italic != value.italic {
        saved.italic = value.italic;
    }
    if saved.align != align {
        saved.align = align;
    }
    if saved.valign != valign {
        saved.valign = valign;
    }
    Ok(())
}

#[cfg(test)]
#[path = "annotation_style/tests.rs"]
mod tests;
