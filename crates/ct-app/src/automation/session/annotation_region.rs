//! Saved RegionEffect fields only; no unit/adoption/renderer validity inference.
use super::{AnnotationRegion, AnnotationRegionKind, ClipPoseValue};
use ct_model::{
    Clip, ClipSource,
    annotation::{AnnotationKind, EffectKind},
};

pub(super) fn inspect(clip: &Clip) -> AnnotationRegion {
    let ClipSource::Annotation(annotation) = &clip.source else {
        return AnnotationRegion::None {};
    };
    let AnnotationKind::Effect(effect) = annotation.kind else {
        return AnnotationRegion::None {};
    };
    AnnotationRegion::Stored {
        kind: match effect.kind {
            EffectKind::Blur => AnnotationRegionKind::Blur,
            EffectKind::Pixelate => AnnotationRegionKind::Pixelate,
            EffectKind::Highlight => AnnotationRegionKind::Highlight,
            EffectKind::Spotlight => AnnotationRegionKind::Spotlight,
        },
        amount: ClipPoseValue::from_saved(effect.amount),
        feather: ClipPoseValue::from_saved(effect.feather),
        ellipse: effect.ellipse,
    }
}

#[cfg(test)]
#[path = "annotation_region/tests.rs"]
mod tests;
