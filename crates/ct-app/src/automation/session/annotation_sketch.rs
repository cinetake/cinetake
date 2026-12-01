//! Constant-work structure inspection, independent of source eligibility/rendering.
use super::{AnnotationSketch, AnnotationSketchCurve, I64};
use ct_model::{Clip, ClipSource, Easing, Time, sketch::Sketch};

pub(super) fn inspect(clip: &Clip) -> AnnotationSketch {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationSketch::None {};
    };
    AnnotationSketch::Stored {
        sketch: annotation.sketch.as_ref().map(|sketch| {
            canonical_duration(sketch).map_or(AnnotationSketchCurve::Custom {}, |duration| {
                AnnotationSketchCurve::Canonical {
                    duration: I64(duration.ticks()),
                }
            })
        }),
    }
}

// Inspect at most two keys; never call Sketch::duration() on arbitrary saved data.
// Core keeps the same tiny private predicate, avoiding a read-to-edit dependency.
fn canonical_duration(sketch: &Sketch) -> Option<Time> {
    let progress = &sketch.progress;
    if progress.value.to_bits() != 0.0_f32.to_bits() || progress.keyframes.len() != 2 {
        return None;
    }
    let first = &progress.keyframes[0];
    let last = &progress.keyframes[1];
    (first.time == Time::ZERO
        && first.value.to_bits() == 0.0_f32.to_bits()
        && first.easing == Easing::Linear
        && last.time > Time::ZERO
        && last.value.to_bits() == 1.0_f32.to_bits()
        && last.easing == Easing::Linear)
        .then_some(last.time)
}

#[cfg(test)]
#[path = "annotation_sketch/tests.rs"]
mod tests;
