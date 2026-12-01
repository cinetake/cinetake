//! Raw saved shadow metadata for any Annotation, not mutation eligibility.
use super::{AnnotationShadow, AnnotationShadowValue, ClipPoseValue};
use ct_model::{Clip, ClipSource};

pub(super) fn inspect(clip: &Clip) -> AnnotationShadow {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationShadow::None {};
    };
    AnnotationShadow::Stored {
        shadow: annotation
            .style
            .shadow
            .as_ref()
            .map_or(AnnotationShadowValue::None {}, |saved| {
                AnnotationShadowValue::Stored {
                    color: saved.color,
                    offset: saved.offset.map(ClipPoseValue::from_saved),
                    blur: ClipPoseValue::from_saved(saved.blur),
                }
            }),
    }
}

#[cfg(test)]
#[path = "annotation_shadow/tests.rs"]
mod tests;
