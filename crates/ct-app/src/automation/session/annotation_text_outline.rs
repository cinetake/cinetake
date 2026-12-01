//! Saved outline on Shape+TextBlock only, with no mutation or font/source lookup.
use super::{AnnotationTextOutline, ClipPoseValue, RawAnnotationTextOutline};
use ct_model::{Clip, ClipSource, annotation::AnnotationKind};

pub(super) fn inspect(clip: &Clip) -> AnnotationTextOutline {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationTextOutline::None {};
    };
    if !matches!(annotation.kind, AnnotationKind::Shape(_)) {
        return AnnotationTextOutline::None {};
    }
    let Some(text) = annotation.text.as_ref() else {
        return AnnotationTextOutline::None {};
    };
    AnnotationTextOutline::Stored {
        outline: text.outline.map(|outline| RawAnnotationTextOutline {
            color: outline.color,
            width: ClipPoseValue::from_saved(outline.width),
            dashed: outline.dashed,
        }),
    }
}

#[cfg(test)]
#[path = "annotation_text_outline/tests.rs"]
mod tests;
