//! Exact saved kind and independent nullable scalar reads, not validity or unit inference.
use super::*;
use ct_model::{Annotation, Time};
use serde_json::json;

#[test]
fn annotation_region_raw_read_keeps_kind_ellipse_and_independent_nullable_legacy_components() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationRegion::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::text("Not a region")));
    assert_eq!(inspect(&clip), AnnotationRegion::None {});
    for (kind, spelling) in [
        (EffectKind::Blur, "blur"),
        (EffectKind::Pixelate, "pixelate"),
        (EffectKind::Highlight, "highlight"),
        (EffectKind::Spotlight, "spotlight"),
    ] {
        let mut a = Annotation::effect(kind);
        let AnnotationKind::Effect(e) = &mut a.kind else {
            unreachable!()
        };
        e.amount = -2.0;
        e.feather = -0.0;
        e.ellipse = true;
        clip.source = ClipSource::Annotation(Box::new(a));
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"stored","kind":spelling,"amount":"-2","feather":"-0","ellipse":true})
        );
    }
    for (amount, feather, expected) in [
        (
            f32::NAN,
            150.5,
            json!({"state":"stored","kind":"spotlight","amount":null,"feather":"150.5","ellipse":true}),
        ),
        (
            0.25,
            f32::NEG_INFINITY,
            json!({"state":"stored","kind":"spotlight","amount":"0.25","feather":null,"ellipse":true}),
        ),
    ] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        let AnnotationKind::Effect(e) = &mut a.kind else {
            unreachable!()
        };
        e.amount = amount;
        e.feather = feather;
        assert_eq!(serde_json::to_value(inspect(&clip)).unwrap(), expected);
    }
}
