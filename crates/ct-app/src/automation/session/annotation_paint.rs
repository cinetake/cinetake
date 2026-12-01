//! Observe all raw Annotation styles, including kinds not admitted for mutation.
use super::{AnnotationPaint, AnnotationStroke, CaptionBackground, ClipPoseValue};
use ct_model::{Clip, ClipSource};

pub(super) fn inspect(clip: &Clip) -> AnnotationPaint {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationPaint::None {};
    };
    AnnotationPaint::Stored {
        fill: annotation
            .style
            .fill
            .map_or(CaptionBackground::None, CaptionBackground::Rgba),
        stroke: annotation
            .style
            .stroke
            .as_ref()
            .map_or(AnnotationStroke::None {}, |stroke| {
                AnnotationStroke::Stored {
                    color: stroke.color,
                    width: ClipPoseValue::from_saved(stroke.width),
                    dashed: stroke.dashed,
                }
            }),
    }
}

#[cfg(test)]
#[path = "annotation_paint/tests.rs"]
mod tests;
