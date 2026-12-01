//! Independent raw components stay visible even for legacy out-of-range/nonfinite values.
use super::*;
use ct_model::{Annotation, Time, annotation::EffectKind};
use serde_json::json;

#[test]
fn annotation_geometry_raw_any_annotation_has_independent_nullable_saved_components() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), AnnotationGeometry::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::effect(EffectKind::Blur)));
    let ClipSource::Annotation(a) = &mut clip.source else {
        unreachable!()
    };
    a.size = [-0.0, -2.0];
    a.style.corner_radius = 2000.0;
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"stored","size":["-0","-2"],"corner_radius":"2000"})
    );
    for (values, expected) in [
        (
            [f32::NAN, 48.0, f32::INFINITY],
            json!({"state":"stored","size":[null,"48"],"corner_radius":null}),
        ),
        (
            [64.0, f32::NEG_INFINITY, -0.0],
            json!({"state":"stored","size":["64",null],"corner_radius":"-0"}),
        ),
    ] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.size = [values[0], values[1]];
        a.style.corner_radius = values[2];
        assert_eq!(serde_json::to_value(inspect(&clip)).unwrap(), expected);
    }
}
