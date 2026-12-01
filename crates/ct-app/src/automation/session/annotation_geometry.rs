//! Raw geometry for any saved Annotation; no render/validity/adoption inference.
use super::{AnnotationGeometry, ClipPoseValue};
use ct_model::{Clip, ClipSource};

pub(super) fn inspect(clip: &Clip) -> AnnotationGeometry {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationGeometry::None {};
    };
    AnnotationGeometry::Stored {
        size: annotation.size.map(ClipPoseValue::from_saved),
        corner_radius: ClipPoseValue::from_saved(annotation.style.corner_radius),
    }
}

#[cfg(test)]
#[path = "annotation_geometry/tests.rs"]
mod tests;
