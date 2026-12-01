//! Bounded saved appearance observation; no font lookup, rendering or validation.
use super::{AnnotationTextStyle, AnnotationVAlign, ClipPoseValue, bounded_text};
use ct_model::{Clip, ClipSource, annotation::VAlign};

pub(super) fn inspect(clip: &Clip) -> AnnotationTextStyle {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationTextStyle::None {};
    };
    let Some(saved) = annotation.text.as_ref() else {
        return AnnotationTextStyle::None {};
    };
    let (font, font_truncated) = bounded_text(&saved.font);
    AnnotationTextStyle::Stored {
        font,
        font_truncated,
        size: ClipPoseValue::from_saved(saved.size),
        color: saved.color,
        bold: saved.bold,
        italic: saved.italic,
        align: saved.align.into(),
        valign: match saved.valign {
            VAlign::Top => AnnotationVAlign::Top,
            VAlign::Middle => AnnotationVAlign::Middle,
            VAlign::Bottom => AnnotationVAlign::Bottom,
        },
    }
}

#[cfg(test)]
#[path = "annotation_style/tests.rs"]
mod tests;
